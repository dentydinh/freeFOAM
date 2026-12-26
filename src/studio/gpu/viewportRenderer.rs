





use crate::DisplayMode;
use crate::camera::OrbitCamera;
use bytemuck::{Pod, Zeroable};
use egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor};
use freeFOAMProtocol::SkinMeshBuffers;
use freeFOAMProtocol::CadmChunk;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use wgpu::util::DeviceExt;

const MAX_PALETTE: usize = 65_536;
pub const MAX_SECTION_PLANES: usize = 6;
const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const SCENE_DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

const MSAA_SAMPLES: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SurfaceVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    faceId: u32,
    scalar: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct EdgeVertex {
    pos: [f32; 3],
    faceIdA: u32,
    faceIdB: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct AuxLineVertex {
    pos: [f32; 3],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OriginTriVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    color: [f32; 4],
}


pub struct PendingBodyUpload {
    pub bodyId: u32,
    pub faceIdOffset: u32,
    pub chunk: CadmChunk,
    pub replaceAll: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    viewProj: [[f32; 4]; 4],
    invViewProj: [[f32; 4]; 4],
    cameraPos: [f32; 4],
    sectionPlanes: [[f32; 4]; MAX_SECTION_PLANES],
    sectionPick: [f32; 4],
    displayParams: [f32; 4],
    camRight: [f32; 4],
    camUp: [f32; 4],
    ucsOrigin: [f32; 4],
    ucsX: [f32; 4],
    ucsY: [f32; 4],
    ucsZ: [f32; 4],
}

pub const PAL_HIDDEN: u8 = 0;
pub const PAL_VISIBLE: u8 = 1;
pub const PAL_SELECTED: u8 = 2;
pub const PAL_HOVERED: u8 = 3;
pub const PAL_TRANSLUCENT: u8 = 4;


#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaptureBackgroundMode {
    #[default]
    Viewport,
    White,
    Transparent,
}

#[derive(Debug, Clone)]
pub struct CaptureRequest {
    pub width: u32,
    pub height: u32,
    pub camera: OrbitCamera,
    pub background: CaptureBackgroundMode,
    pub includeGridAndAxes: bool,
}

#[derive(Debug, Clone)]
pub struct CaptureResult {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Default)]
pub struct ViewportShared {
    pub pendingUploads: Vec<PendingBodyUpload>,
    pub removeBodyIds: Vec<u32>,
    pub clearScene: bool,

    pub pendingSkinUpload: Option<SkinMeshBuffers>,

    pub pendingSliceOverlayUpload: Option<SkinMeshBuffers>,
    pub clearSkinMesh: bool,
    pub clearSliceOverlay: bool,
    pub palette: Vec<[u8; 4]>,
    pub paletteDirty: bool,

    pub paletteActiveLen: usize,

    pub paletteVisEpoch: u64,
    pub pickRequest: Option<[u32; 2]>,
    pub pickResult: Option<u32>,

    pub boxPickRequest: Option<[u32; 4]>,

    pub boxPickResult: Option<Vec<u32>>,
    pub captureRequest: Option<CaptureRequest>,
    pub captureResult: Option<CaptureResult>,
    pub uploadedTris: usize,
    pub uploadedEdges: usize,
    pub uploadedVramBytes: usize,
}

impl ViewportShared {
    pub fn new() -> Arc<Mutex<Self>> {
        let mut palette = vec![[146, 160, 178, PAL_VISIBLE]; MAX_PALETTE];
        palette[0] = [146, 160, 178, PAL_VISIBLE];
        Arc::new(Mutex::new(Self {
            pendingUploads: Vec::new(),
            removeBodyIds: Vec::new(),
            clearScene: false,
            pendingSkinUpload: None,
            pendingSliceOverlayUpload: None,
            clearSkinMesh: false,
            clearSliceOverlay: false,
            palette,
            paletteDirty: true,
            paletteActiveLen: 16,
            paletteVisEpoch: 1,
            pickRequest: None,
            pickResult: None,
            boxPickRequest: None,
            boxPickResult: None,
            captureRequest: None,
            captureResult: None,
            uploadedTris: 0,
            uploadedEdges: 0,
            uploadedVramBytes: 0,
        }))
    }
}


pub struct ViewportPaintCallback {
    pub shared: Arc<Mutex<ViewportShared>>,
    pub camera: OrbitCamera,
    pub sectionPlanes: [[f32; 4]; MAX_SECTION_PLANES],
    pub sectionPlaneCount: u32,
    pub sliceOverlayFaceId: u32,
    pub bboxCenter: [f32; 3],
    pub bboxRadius: f32,
    pub displayMode: DisplayMode,
    pub selectedFace: u32,
    pub hoveredFace: u32,
    pub darkMode: bool,
    pub showGrid: bool,
    pub showOriginTriad: bool,
    pub showCad: bool,
    pub showSkinMesh: bool,
    pub skinWireframeOnly: bool,
    pub showCadEdgesOverMesh: bool,
    pub showOnlyCutLayer: bool,
    pub hasTranslucent: bool,
    pub pickThroughTranslucent: bool,
    pub sliceOverlayActive: bool,
    pub crinkleActive: bool,
    pub viewportPx: [u32; 2],
    pub interacting: bool,
    pub msaaSamples: u32,
    pub renderScale: f32,
    pub interactiveScaleDrop: bool,
    pub interactiveEdgeMode: u8,
    pub edgeHideThreshold: usize,
    pub fastFlatLighting: bool,
    pub ucsOrigin: [f32; 3],
    pub ucsX: [f32; 3],
    pub ucsY: [f32; 3],
    pub ucsZ: [f32; 3],
    pub ucsIsWorld: bool,
}

struct OffscreenTargets {
    renderW: u32,
    renderH: u32,
    pickW: u32,
    pickH: u32,
    sampleCount: u32,
    useLinearBlit: bool,
    _msaaColorTex: Option<wgpu::Texture>,
    msaaColorView: Option<wgpu::TextureView>,
    _colorTex: wgpu::Texture,
    colorView: wgpu::TextureView,
    _msaaDepthTex: wgpu::Texture,
    msaaDepthView: wgpu::TextureView,
    _pickDepthTex: wgpu::Texture,
    pickDepthView: wgpu::TextureView,
    pickTex: wgpu::Texture,
    pickView: wgpu::TextureView,
    blitBindGroup: wgpu::BindGroup,
}

struct GpuBody {
    bodyId: u32,
    surfaceVb: Option<wgpu::Buffer>,
    surfaceIb: Option<wgpu::Buffer>,
    surfaceIndexCount: u32,
    edgeVb: Option<wgpu::Buffer>,
    edgeVertCount: u32,
    tris: usize,
    edges: usize,
    vramBytes: usize,
}


struct ScenePipelines {
    bgPipeline: wgpu::RenderPipeline,
    surfacePipeline: wgpu::RenderPipeline,
    skinSurfacePipeline: wgpu::RenderPipeline,
    stencilCapMaskPipeline: wgpu::RenderPipeline,
    stencilCapFillPipeline: wgpu::RenderPipeline,
    transparentPipeline: wgpu::RenderPipeline,
    edgePipeline: wgpu::RenderPipeline,
    auxLinePipeline: wgpu::RenderPipeline,
    originMeshPipeline: wgpu::RenderPipeline,
    infGridPipeline: wgpu::RenderPipeline,
}

pub struct ViewportGpuResources {
    shader: wgpu::ShaderModule,
    scenePl: wgpu::PipelineLayout,
    msaaSamples: u32,
    surfacePipeline: wgpu::RenderPipeline,
    skinSurfacePipeline: wgpu::RenderPipeline,
    stencilCapMaskPipeline: wgpu::RenderPipeline,
    stencilCapFillPipeline: wgpu::RenderPipeline,
    transparentPipeline: wgpu::RenderPipeline,
    edgePipeline: wgpu::RenderPipeline,
    auxLinePipeline: wgpu::RenderPipeline,
    originMeshPipeline: wgpu::RenderPipeline,
    infGridPipeline: wgpu::RenderPipeline,
    bgPipeline: wgpu::RenderPipeline,
    pickPipeline: wgpu::RenderPipeline,
    blitPipeline: wgpu::RenderPipeline,
    blitLayout: wgpu::BindGroupLayout,
    blitSamplerNearest: wgpu::Sampler,
    blitSamplerLinear: wgpu::Sampler,

    camBuffer: wgpu::Buffer,
    paletteBuffer: wgpu::Buffer,
    sceneBindGroup: wgpu::BindGroup,

    bodies: Vec<GpuBody>,
    skinBody: Option<GpuBody>,
    sliceOverlayBody: Option<GpuBody>,
    triadMeshVb: wgpu::Buffer,
    triadMeshVertCount: u32,
    triadLineVb: wgpu::Buffer,
    triadLineVertCount: u32,

    targets: Option<OffscreenTargets>,
    pickStaging: wgpu::Buffer,
    paletteCpuScratch: Vec<[f32; 4]>,
    lastRenderKey: Option<u64>,
    lastPickKey: Option<u64>,
}

impl ViewportGpuResources {
    pub fn new(device: &wgpu::Device, targetFormat: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("freefoam_viewport_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });

        let camBuffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera_uniform"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let initPalette = vec![[0.57_f32, 0.63, 0.70, 1.0]; MAX_PALETTE];
        let paletteBuffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("patch_palette_storage"),
            contents: bytemuck::cast_slice(&initPalette),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let sceneLayout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let sceneBindGroup = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene_bg"),
            layout: &sceneLayout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: camBuffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: paletteBuffer.as_entire_binding() },
            ],
        });

        let scenePl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene_pl"),
            bind_group_layouts: &[Some(&sceneLayout)],
            immediate_size: 0,
        });

        let surfaceVbLayout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<SurfaceVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 24, shader_location: 2 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 28, shader_location: 3 },
            ],
        };

        let pickDepthStencil = Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        });

        let pickPipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pick_pipeline"),
            layout: Some(&scenePl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("surface_vs"),
                buffers: &[Some(surfaceVbLayout)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("pick_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::R32Uint,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: pickDepthStencil,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let scenePipes = Self::buildScenePipelines(device, &shader, &scenePl, MSAA_SAMPLES);

        let (triadMeshVerts, triadLineVerts) = buildShadedOriginTriad();
        let triadMeshVertCount = triadMeshVerts.len() as u32;
        let triadMeshVb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("origin_triad_mesh_vb"),
            contents: bytemuck::cast_slice(&triadMeshVerts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let triadLineVertCount = triadLineVerts.len() as u32;
        let triadLineVb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("origin_triad_line_vb"),
            contents: bytemuck::cast_slice(&triadLineVerts),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let blitLayout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blit_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let blitPl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blit_pl"),
            bind_group_layouts: &[Some(&blitLayout)],
            immediate_size: 0,
        });

        let blitPipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blit_pipeline"),
            layout: Some(&blitPl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("bg_vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("blit_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: targetFormat,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let blitSamplerNearest = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("blit_sampler_nearest"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let blitSamplerLinear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("blit_sampler_linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let pickStaging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pick_staging_pixel"),
            size: 256,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        Self {
            shader,
            scenePl,
            msaaSamples: MSAA_SAMPLES,
            surfacePipeline: scenePipes.surfacePipeline,
            skinSurfacePipeline: scenePipes.skinSurfacePipeline,
            stencilCapMaskPipeline: scenePipes.stencilCapMaskPipeline,
            stencilCapFillPipeline: scenePipes.stencilCapFillPipeline,
            transparentPipeline: scenePipes.transparentPipeline,
            edgePipeline: scenePipes.edgePipeline,
            auxLinePipeline: scenePipes.auxLinePipeline,
            originMeshPipeline: scenePipes.originMeshPipeline,
            infGridPipeline: scenePipes.infGridPipeline,
            bgPipeline: scenePipes.bgPipeline,
            pickPipeline,
            blitPipeline,
            blitLayout,
            blitSamplerNearest,
            blitSamplerLinear,
            camBuffer,
            paletteBuffer,
            sceneBindGroup,
            bodies: Vec::new(),
            skinBody: None,
            sliceOverlayBody: None,
            triadMeshVb,
            triadMeshVertCount,
            triadLineVb,
            triadLineVertCount,
            targets: None,
            pickStaging,
            paletteCpuScratch: Vec::with_capacity(4096),
            lastRenderKey: None,
            lastPickKey: None,
        }
    }

    fn buildScenePipelines(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        scenePl: &wgpu::PipelineLayout,
        sampleCount: u32,
    ) -> ScenePipelines {
        let msaaState = wgpu::MultisampleState {
            count: sampleCount,
            mask: !0,
            alpha_to_coverage_enabled: false,
        };

        let bgPipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bg_pipeline"),
            layout: Some(scenePl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("bg_vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("bg_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SCENE_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: msaaState,
            multiview_mask: None,
            cache: None,
        });

        let surfaceVbLayout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<SurfaceVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 24, shader_location: 2 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 28, shader_location: 3 },
            ],
        };

        let surfaceDepthStencil = Some(wgpu::DepthStencilState {
            format: SCENE_DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState {
                constant: -1,
                slope_scale: -0.25,
                clamp: 0.0,
            },
        });

        let surfacePipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("surface_pipeline"),
            layout: Some(scenePl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("surface_vs"),
                buffers: &[Some(surfaceVbLayout.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("surface_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: surfaceDepthStencil,
            multisample: msaaState,
            multiview_mask: None,
            cache: None,
        });

        let skinSurfacePipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("skin_surface_pipeline"),
            layout: Some(scenePl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("surface_vs"),
                buffers: &[Some(surfaceVbLayout.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("surface_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SCENE_DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: -2,
                    slope_scale: -1.5,
                    clamp: 0.0,
                },
            }),
            multisample: msaaState,
            multiview_mask: None,
            cache: None,
        });

        let stencilCapMaskPipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stencil_cap_mask_pipeline"),
            layout: Some(scenePl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("surface_vs"),
                buffers: &[Some(surfaceVbLayout.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("stencil_mask_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::empty(),
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SCENE_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState {
                    front: wgpu::StencilFaceState {
                        compare: wgpu::CompareFunction::Always,
                        fail_op: wgpu::StencilOperation::Keep,
                        depth_fail_op: wgpu::StencilOperation::Keep,
                        pass_op: wgpu::StencilOperation::DecrementWrap,
                    },
                    back: wgpu::StencilFaceState {
                        compare: wgpu::CompareFunction::Always,
                        fail_op: wgpu::StencilOperation::Keep,
                        depth_fail_op: wgpu::StencilOperation::Keep,
                        pass_op: wgpu::StencilOperation::IncrementWrap,
                    },
                    read_mask: 0xFF,
                    write_mask: 0xFF,
                },
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: msaaState,
            multiview_mask: None,
            cache: None,
        });

        let stencilCapFillPipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("stencil_cap_fill_pipeline"),
            layout: Some(scenePl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("stencil_cap_vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("stencil_cap_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SCENE_DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: wgpu::StencilState {
                    front: wgpu::StencilFaceState {
                        compare: wgpu::CompareFunction::NotEqual,
                        fail_op: wgpu::StencilOperation::Keep,
                        depth_fail_op: wgpu::StencilOperation::Keep,
                        pass_op: wgpu::StencilOperation::Keep,
                    },
                    back: wgpu::StencilFaceState {
                        compare: wgpu::CompareFunction::NotEqual,
                        fail_op: wgpu::StencilOperation::Keep,
                        depth_fail_op: wgpu::StencilOperation::Keep,
                        pass_op: wgpu::StencilOperation::Keep,
                    },
                    read_mask: 0xFF,
                    write_mask: 0x00,
                },
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: msaaState,
            multiview_mask: None,
            cache: None,
        });

        let transparentPipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("transparent_pipeline"),
            layout: Some(scenePl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("surface_vs"),
                buffers: &[Some(surfaceVbLayout)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("transparent_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SCENE_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: msaaState,
            multiview_mask: None,
            cache: None,
        });

        let edgeVbLayout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<EdgeVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 16, shader_location: 2 },
            ],
        };

        let edgePipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("edge_pipeline"),
            layout: Some(scenePl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("edge_vs"),
                buffers: &[Some(edgeVbLayout)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("edge_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SCENE_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: msaaState,
            multiview_mask: None,
            cache: None,
        });

        let auxVbLayout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<AuxLineVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 12, shader_location: 1 },
            ],
        };

        let auxLinePipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("aux_line_pipeline"),
            layout: Some(scenePl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("aux_line_vs"),
                buffers: &[Some(auxVbLayout)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("aux_line_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SCENE_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: msaaState,
            multiview_mask: None,
            cache: None,
        });

        let infGridPipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("inf_grid_pipeline"),
            layout: Some(scenePl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("inf_grid_vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("inf_grid_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SCENE_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: msaaState,
            multiview_mask: None,
            cache: None,
        });

        let originMeshVbLayout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<OriginTriVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 24, shader_location: 2 },
            ],
        };

        let originMeshPipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("origin_mesh_pipeline"),
            layout: Some(scenePl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("origin_mesh_vs"),
                buffers: &[Some(originMeshVbLayout)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("origin_mesh_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SCENE_DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: msaaState,
            multiview_mask: None,
            cache: None,
        });

        ScenePipelines {
            bgPipeline,
            surfacePipeline,
            skinSurfacePipeline,
            stencilCapMaskPipeline,
            stencilCapFillPipeline,
            transparentPipeline,
            edgePipeline,
            auxLinePipeline,
            originMeshPipeline,
            infGridPipeline,
        }
    }

    fn ensureMsaaPipelines(&mut self, device: &wgpu::Device, sampleCount: u32) {
        let req = if sampleCount >= 4 { 4 } else { 1 };
        if self.msaaSamples == req {
            return;
        }
        let pipes = Self::buildScenePipelines(device, &self.shader, &self.scenePl, req);
        self.bgPipeline = pipes.bgPipeline;
        self.surfacePipeline = pipes.surfacePipeline;
        self.skinSurfacePipeline = pipes.skinSurfacePipeline;
        self.stencilCapMaskPipeline = pipes.stencilCapMaskPipeline;
        self.stencilCapFillPipeline = pipes.stencilCapFillPipeline;
        self.transparentPipeline = pipes.transparentPipeline;
        self.edgePipeline = pipes.edgePipeline;
        self.auxLinePipeline = pipes.auxLinePipeline;
        self.originMeshPipeline = pipes.originMeshPipeline;
        self.infGridPipeline = pipes.infGridPipeline;
        self.msaaSamples = req;
        self.targets = None;
        self.lastRenderKey = None;
    }

    fn ensureTargets(
        &mut self,
        device: &wgpu::Device,
        renderW: u32,
        renderH: u32,
        pickW: u32,
        pickH: u32,
        sampleCount: u32,
        useLinearBlit: bool,
    ) {
        let rw = renderW.max(1);
        let rh = renderH.max(1);
        let pw = pickW.max(1);
        let ph = pickH.max(1);
        if self.targets.as_ref().is_some_and(|t| {
            t.renderW == rw
                && t.renderH == rh
                && t.pickW == pw
                && t.pickH == ph
                && t.sampleCount == sampleCount
                && t.useLinearBlit == useLinearBlit
        }) {
            return;
        }

        let (msaaColorTex, msaaColorView) = if sampleCount > 1 {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("viewport_msaa_color"),
                size: wgpu::Extent3d { width: rw, height: rh, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: sampleCount,
                dimension: wgpu::TextureDimension::D2,
                format: OFFSCREEN_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = tex.create_view(&Default::default());
            (Some(tex), Some(view))
        } else {
            (None, None)
        };

        let colorTex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("viewport_color_resolved"),
            size: wgpu::Extent3d { width: rw, height: rh, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let colorView = colorTex.create_view(&Default::default());

        let msaaDepthTex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("viewport_msaa_depth_revz"),
            size: wgpu::Extent3d { width: rw, height: rh, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: sampleCount,
            dimension: wgpu::TextureDimension::D2,
            format: SCENE_DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let msaaDepthView = msaaDepthTex.create_view(&Default::default());

        let pickDepthTex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("viewport_pick_depth_1x"),
            size: wgpu::Extent3d { width: pw, height: ph, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let pickDepthView = pickDepthTex.create_view(&Default::default());

        let pickTex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("viewport_pick_r32u"),
            size: wgpu::Extent3d { width: pw, height: ph, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Uint,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let pickView = pickTex.create_view(&Default::default());

        let sampler = if useLinearBlit {
            &self.blitSamplerLinear
        } else {
            &self.blitSamplerNearest
        };
        let blitBindGroup = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blit_bg"),
            layout: &self.blitLayout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&colorView) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        });

        self.targets = Some(OffscreenTargets {
            renderW: rw,
            renderH: rh,
            pickW: pw,
            pickH: ph,
            sampleCount,
            useLinearBlit,
            _msaaColorTex: msaaColorTex,
            msaaColorView,
            _colorTex: colorTex,
            colorView,
            _msaaDepthTex: msaaDepthTex,
            msaaDepthView,
            _pickDepthTex: pickDepthTex,
            pickDepthView,
            pickTex,
            pickView,
            blitBindGroup,
        });
        self.lastRenderKey = None;
        self.lastPickKey = None;
    }



    fn uploadBody(&mut self, device: &wgpu::Device, up: PendingBodyUpload) -> (usize, usize, usize) {
        if up.replaceAll {
            self.bodies.clear();
        } else {
            self.bodies.retain(|b| b.bodyId != up.bodyId);
        }

        let numTris = up.chunk.numTris();
        let (sVerts, sIndices) = buildIndexedSurface(&up.chunk, up.faceIdOffset);

        let mut eVerts = Vec::new();
        if let Some(ref edges) = up.chunk.edgeIndices {
            let nPos = up.chunk.positions.len() / 3;
            let mut vertFaceId = vec![0u32; nPos];
            let mut triEdgeFaces: HashMap<([i64; 3], [i64; 3]), [u32; 2]> = HashMap::new();
            let mut posFaces: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
            for (t, tri) in up.chunk.indices.chunks_exact(3).enumerate() {
                let rawFid = up
                    .chunk
                    .triFaceIds
                    .as_ref()
                    .and_then(|v| v.get(t).copied())
                    .unwrap_or(1)
                    .max(1);
                let fid = rawFid.saturating_add(up.faceIdOffset);
                let mut qs = [[0i64; 3]; 3];
                for (k, &vi) in tri.iter().enumerate() {
                    let idx = vi as usize;
                    if let Some(slot) = vertFaceId.get_mut(idx) {
                        if *slot == 0 {
                            *slot = fid;
                        }
                    }
                    let qp = crate::quantizePos(posAt(&up.chunk.positions, idx));
                    qs[k] = qp;
                    let list = posFaces.entry(qp).or_default();
                    if !list.contains(&fid) {
                        list.push(fid);
                    }
                }
                for (qa, qb) in [(qs[0], qs[1]), (qs[1], qs[2]), (qs[2], qs[0])] {
                    if qa == qb {
                        continue;
                    }
                    let key = if qa <= qb { (qa, qb) } else { (qb, qa) };
                    let pair = triEdgeFaces.entry(key).or_insert([0, 0]);
                    if pair[0] == 0 {
                        pair[0] = fid;
                    } else if pair[0] != fid && pair[1] == 0 {
                        pair[1] = fid;
                    }
                }
            }
            let hasSurfaceTris = !up.chunk.indices.is_empty();
            let segCount = edges.len() / 2;
            let mut segData: Vec<([f32; 3], [f32; 3], u32, u32, u32)> = Vec::with_capacity(segCount);
            let mut edgeIdFaces: HashMap<u32, [u32; 2]> = HashMap::new();
            for (segIdx, pair) in edges.chunks_exact(2).enumerate() {
                let a = pair[0] as usize;
                let b = pair[1] as usize;
                let pa = posAt(&up.chunk.positions, a);
                let pb = posAt(&up.chunk.positions, b);
                let qa = crate::quantizePos(pa);
                let qb = crate::quantizePos(pb);
                let edgeKey = if qa <= qb { (qa, qb) } else { (qb, qa) };
                let eid = up.chunk.edgeIds.get(segIdx).copied().unwrap_or(0);
                let (faceIdA, faceIdB) = if let Some(&[fa, fb]) = triEdgeFaces.get(&edgeKey) {
                    (fa, fb)
                } else {
                    let mut shared = [0u32; 2];
                    let mut nShared = 0usize;
                    if let (Some(la), Some(lb)) = (posFaces.get(&qa), posFaces.get(&qb)) {
                        for &fa in la {
                            if lb.contains(&fa) {
                                shared[nShared] = fa;
                                nShared += 1;
                                if nShared == 2 {
                                    break;
                                }
                            }
                        }
                    }
                    if nShared > 0 {
                        (shared[0], shared[1])
                    } else if !hasSurfaceTris {
                        (0, 0)
                    } else {
                        let f = vertFaceId
                            .get(a)
                            .copied()
                            .filter(|&id| id != 0)
                            .or_else(|| vertFaceId.get(b).copied().filter(|&id| id != 0))
                            .or_else(|| posFaces.get(&qa).and_then(|l| l.first().copied()))
                            .or_else(|| posFaces.get(&qb).and_then(|l| l.first().copied()))
                            .unwrap_or(0);
                        (f, 0)
                    }
                };
                if eid != 0 && (faceIdA != 0 || faceIdB != 0) {
                    let slot = edgeIdFaces.entry(eid).or_insert([0, 0]);
                    for f in [faceIdA, faceIdB] {
                        if f == 0 {
                            continue;
                        }
                        if slot[0] == 0 {
                            slot[0] = f;
                        } else if slot[0] != f && slot[1] == 0 {
                            slot[1] = f;
                        }
                    }
                }
                segData.push((pa, pb, eid, faceIdA, faceIdB));
            }
            let mut surfSamples: Vec<([f32; 3], u32)> = Vec::new();
            let anyUnresolvedBrep = hasSurfaceTris
                && segData.iter().any(|&(_, _, eid, fa, fb)| {
                    eid != 0 && fa == 0 && fb == 0 && !edgeIdFaces.contains_key(&eid)
                });
            if anyUnresolvedBrep {
                surfSamples.reserve(nPos.min(16384));
                let step = (nPos / 16384).max(1);
                for idx in (0..nPos).step_by(step) {
                    let fid = vertFaceId[idx];
                    if fid != 0 {
                        surfSamples.push((posAt(&up.chunk.positions, idx), fid));
                    }
                }
                let mut edgeMidFallback: HashMap<u32, u32> = HashMap::new();
                for &(pa, pb, eid, fa, fb) in &segData {
                    if eid == 0 || fa != 0 || fb != 0 || edgeIdFaces.contains_key(&eid) || edgeMidFallback.contains_key(&eid) {
                        continue;
                    }
                    let mid = [(pa[0] + pb[0]) * 0.5, (pa[1] + pb[1]) * 0.5, (pa[2] + pb[2]) * 0.5];
                    let mut bestFid = 0u32;
                    let mut bestD2 = f32::MAX;
                    for &(sp, fid) in &surfSamples {
                        let dx = sp[0] - mid[0];
                        let dy = sp[1] - mid[1];
                        let dz = sp[2] - mid[2];
                        let d2 = dx * dx + dy * dy + dz * dz;
                        if d2 < bestD2 {
                            bestD2 = d2;
                            bestFid = fid;
                        }
                    }
                    if bestFid != 0 {
                        edgeMidFallback.insert(eid, bestFid);
                    }
                }
                for (eid, fid) in edgeMidFallback {
                    edgeIdFaces.entry(eid).or_insert([fid, 0]);
                }
            }
            eVerts.reserve(edges.len());
            for (pa, pb, eid, mut faceIdA, mut faceIdB) in segData {
                if eid != 0
                    && let Some(&[ea, eb]) = edgeIdFaces.get(&eid)
                {
                    if faceIdA == 0 {
                        faceIdA = ea;
                        faceIdB = eb;
                    } else if faceIdB == 0 {
                        if ea != 0 && ea != faceIdA {
                            faceIdB = ea;
                        } else if eb != 0 && eb != faceIdA {
                            faceIdB = eb;
                        }
                    }
                }
                eVerts.push(EdgeVertex { pos: pa, faceIdA, faceIdB });
                eVerts.push(EdgeVertex { pos: pb, faceIdA, faceIdB });
            }
        }

        let sVBytes = sVerts.len() * std::mem::size_of::<SurfaceVertex>();
        let sIBytes = sIndices.len() * std::mem::size_of::<u32>();
        let eBytes = eVerts.len() * std::mem::size_of::<EdgeVertex>();

        let (surfaceVb, surfaceIb, surfaceIndexCount) =
            if !sVerts.is_empty() && !sIndices.is_empty() {
                (
                    Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("cadm_surface_vb"),
                        contents: bytemuck::cast_slice(&sVerts),
                        usage: wgpu::BufferUsages::VERTEX,
                    })),
                    Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("cadm_surface_ib"),
                        contents: bytemuck::cast_slice(&sIndices),
                        usage: wgpu::BufferUsages::INDEX,
                    })),
                    sIndices.len() as u32,
                )
            } else {
                (None, None, 0)
            };

        let edgeVb = if !eVerts.is_empty() {
            Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("cadm_edge_vb"),
                contents: bytemuck::cast_slice(&eVerts),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        } else {
            None
        };
        let edgeVertCount = eVerts.len() as u32;

        self.bodies.push(GpuBody {
            bodyId: up.bodyId,
            surfaceVb,
            surfaceIb,
            surfaceIndexCount,
            edgeVb,
            edgeVertCount,
            tris: numTris,
            edges: eVerts.len() / 2,
            vramBytes: sVBytes + sIBytes + eBytes,
        });
        self.lastRenderKey = None;
        self.lastPickKey = None;

        self.totalStats()
    }


    fn uploadSkinBuffers(device: &wgpu::Device, bodyId: u32, buf: SkinMeshBuffers) -> GpuBody {
        let nVerts = buf.vertFaceIds.len();
        let mut sVerts = Vec::with_capacity(nVerts);
        for i in 0..nVerts {
            sVerts.push(SurfaceVertex {
                pos: posAt(&buf.positions, i),
                normal: posAt(&buf.normals, i),
                faceId: buf.vertFaceIds[i],
                scalar: 0.5,
            });
        }
        let mut eVerts = Vec::with_capacity(buf.edgePositions.len());
        for (i, &pos) in buf.edgePositions.iter().enumerate() {
            let fid = buf.edgeFaceIds.get(i).copied().unwrap_or(0);
            eVerts.push(EdgeVertex { pos, faceIdA: fid, faceIdB: 0 });
        }

        let sVBytes = sVerts.len() * std::mem::size_of::<SurfaceVertex>();
        let sIBytes = buf.indices.len() * std::mem::size_of::<u32>();
        let eBytes = eVerts.len() * std::mem::size_of::<EdgeVertex>();
        let tris = buf.indices.len() / 3;

        let (surfaceVb, surfaceIb, surfaceIndexCount) =
            if !sVerts.is_empty() && !buf.indices.is_empty() {
                (
                    Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("skinmesh_surface_vb"),
                        contents: bytemuck::cast_slice(&sVerts),
                        usage: wgpu::BufferUsages::VERTEX,
                    })),
                    Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("skinmesh_surface_ib"),
                        contents: bytemuck::cast_slice(&buf.indices),
                        usage: wgpu::BufferUsages::INDEX,
                    })),
                    buf.indices.len() as u32,
                )
            } else {
                (None, None, 0)
            };

        let edgeVb = if !eVerts.is_empty() {
            Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("skinmesh_edge_vb"),
                contents: bytemuck::cast_slice(&eVerts),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        } else {
            None
        };
        let edgeVertCount = eVerts.len() as u32;

        GpuBody {
            bodyId,
            surfaceVb,
            surfaceIb,
            surfaceIndexCount,
            edgeVb,
            edgeVertCount,
            tris,
            edges: eVerts.len() / 2,
            vramBytes: sVBytes + sIBytes + eBytes,
        }
    }

    fn totalStats(&self) -> (usize, usize, usize) {
        let mut tris = 0;
        let mut edges = 0;
        let mut vram = 0;
        for b in &self.bodies {
            tris += b.tris;
            edges += b.edges;
            vram += b.vramBytes;
        }
        if let Some(ref sb) = self.skinBody {
            tris += sb.tris;
            edges += sb.edges;
            vram += sb.vramBytes;
        }
        (tris, edges, vram)
    }

    fn totalEdgeVerts(&self) -> u32 {
        let cadE: u32 = self.bodies.iter().map(|b| b.edgeVertCount).sum();
        let skinE = self.skinBody.as_ref().map(|b| b.edgeVertCount).unwrap_or(0);
        cadE.saturating_add(skinE)
    }

    fn hasSurface(&self) -> bool {
        self.bodies.iter().any(|b| b.surfaceIndexCount > 0 && b.surfaceVb.is_some() && b.surfaceIb.is_some())
            || self.skinBody.as_ref().is_some_and(|b| b.surfaceIndexCount > 0)
            || self.sliceOverlayBody.as_ref().is_some_and(|b| b.surfaceIndexCount > 0)
    }
}




fn buildIndexedSurface(chunk: &CadmChunk, faceIdOffset: u32) -> (Vec<SurfaceVertex>, Vec<u32>) {
    let numTris = chunk.numTris();
    let hasVertexNormals = chunk.normals.is_some();
    let mut sVerts = Vec::with_capacity(numTris);
    let mut sIndices = Vec::with_capacity(numTris * 3);
    let mut dedup: HashMap<(u32, u32), u32> = HashMap::with_capacity(numTris);

    for t in 0..numTris {
        let i0 = chunk.indices[t * 3];
        let i1 = chunk.indices[t * 3 + 1];
        let i2 = chunk.indices[t * 3 + 2];
        let p0 = posAt(&chunk.positions, i0 as usize);
        let p1 = posAt(&chunk.positions, i1 as usize);
        let p2 = posAt(&chunk.positions, i2 as usize);
        let localFid = chunk.triFaceIds.as_ref().and_then(|f| f.get(t).copied()).unwrap_or(1);
        let fid = localFid.saturating_add(faceIdOffset);

        let faceN = if !hasVertexNormals {
            glam::Vec3::from(p1)
                .sub(glam::Vec3::from(p0))
                .cross(glam::Vec3::from(p2) - glam::Vec3::from(p0))
                .normalize_or_zero()
                .to_array()
        } else {
            [0.0; 3]
        };

        for (idxU32, pos) in [(i0, p0), (i1, p1), (i2, p2)] {
            if hasVertexNormals {
                let key = (idxU32, fid);
                if let Some(&existing) = dedup.get(&key) {
                    sIndices.push(existing);
                    continue;
                }
                let newIdx = sVerts.len() as u32;
                let idx = idxU32 as usize;
                let normal = chunk
                    .normals
                    .as_ref()
                    .map(|ns| posAt(ns, idx))
                    .unwrap_or(faceN);
                let scalar = chunk.scalars.as_ref().and_then(|s| s.get(idx).copied()).unwrap_or(0.5);
                sVerts.push(SurfaceVertex { pos, normal, faceId: fid, scalar });
                dedup.insert(key, newIdx);
                sIndices.push(newIdx);
            } else {

                let newIdx = sVerts.len() as u32;
                let scalar = chunk.scalars.as_ref().and_then(|s| s.get(idxU32 as usize).copied()).unwrap_or(0.5);
                sVerts.push(SurfaceVertex { pos, normal: faceN, faceId: fid, scalar });
                sIndices.push(newIdx);
            }
        }
    }

    (sVerts, sIndices)
}

use std::ops::Sub as _;

fn posAt(arr: &[f32], idx: usize) -> [f32; 3] {
    let o = idx * 3;
    if o + 2 < arr.len() {
        [arr[o], arr[o + 1], arr[o + 2]]
    } else {
        [0.0; 3]
    }
}

impl CallbackTrait for ViewportPaintCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &ScreenDescriptor,
        eguiEncoder: &mut wgpu::CommandEncoder,
        callbackResources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(res) = callbackResources.get_mut::<ViewportGpuResources>() else {
            return Vec::new();
        };

        let w = self.viewportPx[0].max(1);
        let h = self.viewportPx[1].max(1);
        let reqMsaa = if self.msaaSamples >= 4 { 4 } else { 1 };
        res.ensureMsaaPipelines(device, reqMsaa);
        let baseScale = self.renderScale.clamp(0.5, 1.0);
        let effectiveScale = if self.interacting && self.interactiveScaleDrop {
            (baseScale * 0.7).clamp(0.5, 1.0)
        } else {
            baseScale
        };
        let renderW = ((w as f32 * effectiveScale).round() as u32).max(1);
        let renderH = ((h as f32 * effectiveScale).round() as u32).max(1);
        let useLinearBlit = renderW != w || renderH != h;
        res.ensureTargets(device, renderW, renderH, w, h, res.msaaSamples, useLinearBlit);

        let mut pickPx = None;
        let mut boxPickRect = None;
        let mut paletteChanged = false;
        let mut visEpoch = 0u64;
        if let Ok(mut shared) = self.shared.lock() {
            if shared.clearScene {
                shared.clearScene = false;
                res.bodies.clear();
                res.skinBody = None;
                res.sliceOverlayBody = None;
                res.lastRenderKey = None;
                res.lastPickKey = None;
                shared.uploadedTris = 0;
                shared.uploadedEdges = 0;
                shared.uploadedVramBytes = 0;
            }
            if shared.clearSkinMesh {
                shared.clearSkinMesh = false;
                res.skinBody = None;
                res.sliceOverlayBody = None;
                res.lastRenderKey = None;
                res.lastPickKey = None;
                let (tris, edges, vram) = res.totalStats();
                shared.uploadedTris = tris;
                shared.uploadedEdges = edges;
                shared.uploadedVramBytes = vram;
            }
            if shared.clearSliceOverlay {
                shared.clearSliceOverlay = false;
                res.sliceOverlayBody = None;
                res.lastRenderKey = None;
                res.lastPickKey = None;
            }
            if !shared.removeBodyIds.is_empty() {
                let ids = std::mem::take(&mut shared.removeBodyIds);
                res.bodies.retain(|b| !ids.contains(&b.bodyId));
                res.lastRenderKey = None;
                res.lastPickKey = None;
                let (tris, edges, vram) = res.totalStats();
                shared.uploadedTris = tris;
                shared.uploadedEdges = edges;
                shared.uploadedVramBytes = vram;
            }
            if !shared.pendingUploads.is_empty() {
                let uploads = std::mem::take(&mut shared.pendingUploads);
                for up in uploads {
                    let (tris, edges, vram) = res.uploadBody(device, up);
                    shared.uploadedTris = tris;
                    shared.uploadedEdges = edges;
                    shared.uploadedVramBytes = vram;
                }
            }
            if let Some(skinBuf) = shared.pendingSkinUpload.take() {
                res.skinBody = Some(ViewportGpuResources::uploadSkinBuffers(device, u32::MAX - 1, skinBuf));
                res.lastRenderKey = None;
                res.lastPickKey = None;
                let (tris, edges, vram) = res.totalStats();
                shared.uploadedTris = tris;
                shared.uploadedEdges = edges;
                shared.uploadedVramBytes = vram;
            }
            if let Some(overlayBuf) = shared.pendingSliceOverlayUpload.take() {
                res.sliceOverlayBody = Some(ViewportGpuResources::uploadSkinBuffers(device, u32::MAX, overlayBuf));
                res.lastRenderKey = None;
                res.lastPickKey = None;
            }
            if shared.paletteDirty {
                let count = shared.paletteActiveLen.clamp(1, MAX_PALETTE);
                res.paletteCpuScratch.clear();
                res.paletteCpuScratch.reserve(count);
                for rgba in shared.palette.iter().take(count) {
                    let stateA = match rgba[3] {
                        PAL_HIDDEN => 0.0,
                        PAL_SELECTED => 2.0,
                        PAL_HOVERED => 3.0,
                        PAL_TRANSLUCENT => 0.28,
                        _ => 1.0,
                    };
                    res.paletteCpuScratch.push([
                        srgbToLinear(rgba[0]),
                        srgbToLinear(rgba[1]),
                        srgbToLinear(rgba[2]),
                        stateA,
                    ]);
                }
                queue.write_buffer(
                    &res.paletteBuffer,
                    0,
                    bytemuck::cast_slice(&res.paletteCpuScratch),
                );
                shared.paletteDirty = false;
                paletteChanged = true;
            }
            visEpoch = shared.paletteVisEpoch;
            pickPx = shared.pickRequest.take();
            boxPickRect = shared.boxPickRequest.take();
        }

        let aspect = w as f32 / h as f32;
        let viewProj = self.camera.viewProjReversedZ(aspect);
        let invViewProj = viewProj.inverse();
        let eye = self.camera.eye();
        let camR = self.camera.right();
        let camU = self.camera.up();

        let activePlaneCount = self.sectionPlaneCount.min(MAX_SECTION_PLANES as u32);
        let useSliceOverlay =
            self.showSkinMesh && activePlaneCount > 0 && self.sliceOverlayActive && res.sliceOverlayBody.is_some();
        let onlyCutActive = self.showOnlyCutLayer && self.crinkleActive && useSliceOverlay;

        let uniform = CameraUniform {
            viewProj: viewProj.to_cols_array_2d(),
            invViewProj: invViewProj.to_cols_array_2d(),
            cameraPos: [eye.x, eye.y, eye.z, self.bboxRadius.max(0.25)],
            sectionPlanes: self.sectionPlanes,
            sectionPick: [
                activePlaneCount as f32,
                if useSliceOverlay { self.sliceOverlayFaceId as f32 } else { 0.0 },
                self.selectedFace as f32,
                self.hoveredFace as f32,
            ],
            displayParams: [
                if self.displayMode == DisplayMode::ScalarField { 1.0 } else { 0.0 },
                if self.displayMode == DisplayMode::Wireframe { 0.88 } else { 0.56 },
                if self.darkMode { 1.0 } else { 0.0 },
                self.camera.distance,
            ],
            camRight: [
                camR.x,
                camR.y,
                camR.z,
                if self.fastFlatLighting { 1.0 } else { 0.0 },
            ],
            camUp: [
                camU.x,
                camU.y,
                camU.z,
                if self.pickThroughTranslucent { 1.0 } else { 0.0 },
            ],
            ucsOrigin: [
                self.ucsOrigin[0],
                self.ucsOrigin[1],
                self.ucsOrigin[2],
                if self.ucsIsWorld { 0.0 } else { 1.0 },
            ],
            ucsX: [self.ucsX[0], self.ucsX[1], self.ucsX[2], self.bboxCenter[0]],
            ucsY: [self.ucsY[0], self.ucsY[1], self.ucsY[2], self.bboxCenter[1]],
            ucsZ: [self.ucsZ[0], self.ucsZ[1], self.ucsZ[2], self.bboxCenter[2]],
        };

        let suppressEdges = match self.interactiveEdgeMode {
            0 => self.interacting && (res.totalEdgeVerts() as usize) > self.edgeHideThreshold,
            1 => self.interacting,
            _ => false,
        };
        let renderFlags = (u8::from(self.skinWireframeOnly))
            | (u8::from(self.showCadEdgesOverMesh) << 1)
            | (u8::from(onlyCutActive) << 2)
            | (u8::from(self.hasTranslucent) << 3);
        let renderKey = xxhashKey(
            &uniform,
            self.displayMode,
            renderW,
            renderH,
            suppressEdges,
            self.showGrid,
            self.showOriginTriad,
            self.showCad,
            self.showSkinMesh,
            useSliceOverlay,
            renderFlags,
        );
        let pickKey = pickCacheKey(
            &uniform,
            w,
            h,
            visEpoch,
            self.showCad,
            self.showSkinMesh && !self.skinWireframeOnly,
            useSliceOverlay,
            self.pickThroughTranslucent,
        );
        let needsRedraw = paletteChanged || res.lastRenderKey != Some(renderKey);
        let needsPickRender =
            (pickPx.is_some() || boxPickRect.is_some()) && res.lastPickKey != Some(pickKey);

        let encodeScenePass = |pass: &mut wgpu::RenderPass<'_>,
                               drawBg: bool,
                               drawEdgesAllowed: bool,
                               includeGridAxes: bool| {
            if drawBg {
                pass.set_pipeline(&res.bgPipeline);
                pass.set_bind_group(0, &res.sceneBindGroup, &[]);
                pass.draw(0..3, 0..1);
            }

            let drawSkin = self.showSkinMesh && !onlyCutActive;
            let hasCadSurface =
                self.showCad && !onlyCutActive && res.bodies.iter().any(|b| b.surfaceIndexCount > 0);

            if self.displayMode != DisplayMode::Wireframe && res.hasSurface() {
                if hasCadSurface {
                    pass.set_pipeline(&res.surfacePipeline);
                    pass.set_bind_group(0, &res.sceneBindGroup, &[]);
                    for body in &res.bodies {
                        if let (Some(vb), Some(ib)) = (&body.surfaceVb, &body.surfaceIb)
                            && body.surfaceIndexCount > 0
                        {
                            pass.set_vertex_buffer(0, vb.slice(..));
                            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                            pass.draw_indexed(0..body.surfaceIndexCount, 0, 0..1);
                        }
                    }

                    if activePlaneCount > 0 {
                        pass.set_stencil_reference(0);
                        pass.set_pipeline(&res.stencilCapMaskPipeline);
                        pass.set_bind_group(0, &res.sceneBindGroup, &[]);
                        for body in &res.bodies {
                            if let (Some(vb), Some(ib)) = (&body.surfaceVb, &body.surfaceIb)
                                && body.surfaceIndexCount > 0
                            {
                                pass.set_vertex_buffer(0, vb.slice(..));
                                pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                                pass.draw_indexed(0..body.surfaceIndexCount, 0, 0..1);
                            }
                        }
                        pass.set_pipeline(&res.stencilCapFillPipeline);
                        pass.set_bind_group(0, &res.sceneBindGroup, &[]);
                        pass.draw(0..6, 0..activePlaneCount);
                    }
                }

                if drawSkin
                    && !self.skinWireframeOnly
                    && let Some(sb) = res.skinBody.as_ref()
                    && let (Some(vb), Some(ib)) = (&sb.surfaceVb, &sb.surfaceIb)
                    && sb.surfaceIndexCount > 0
                {
                    pass.set_pipeline(&res.skinSurfacePipeline);
                    pass.set_bind_group(0, &res.sceneBindGroup, &[]);
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..sb.surfaceIndexCount, 0, 0..1);
                }

                if useSliceOverlay
                    && !self.skinWireframeOnly
                    && let Some(ob) = res.sliceOverlayBody.as_ref()
                    && let (Some(vb), Some(ib)) = (&ob.surfaceVb, &ob.surfaceIb)
                    && ob.surfaceIndexCount > 0
                {
                    pass.set_pipeline(&res.surfacePipeline);
                    pass.set_bind_group(0, &res.sceneBindGroup, &[]);
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..ob.surfaceIndexCount, 0, 0..1);
                }
            }

            let drawEdges = matches!(
                self.displayMode,
                DisplayMode::ShadedWithEdges | DisplayMode::Wireframe
            ) && drawEdgesAllowed;
            let hasFreeWires = self.showCad
                && !onlyCutActive
                && res
                    .bodies
                    .iter()
                    .any(|b| b.edgeVb.is_some() && b.edgeVertCount > 0 && b.surfaceIndexCount == 0);

            if drawEdges || hasFreeWires || self.skinWireframeOnly || self.showCadEdgesOverMesh {
                pass.set_pipeline(&res.edgePipeline);
                pass.set_bind_group(0, &res.sceneBindGroup, &[]);
                let drawAllCadEdges = !onlyCutActive
                    && ((self.showCad && drawEdges) || (self.showCadEdgesOverMesh && drawEdgesAllowed));
                if drawAllCadEdges || hasFreeWires {
                    for body in &res.bodies {
                        let isWireOnly = body.surfaceIndexCount == 0;
                        if (drawAllCadEdges || isWireOnly)
                            && let Some(ref eb) = body.edgeVb
                            && body.edgeVertCount > 0
                        {
                            pass.set_vertex_buffer(0, eb.slice(..));
                            pass.draw(0..body.edgeVertCount, 0..1);
                        }
                    }
                }
                if drawSkin
                    && (drawEdges || self.skinWireframeOnly)
                    && let Some(sb) = res.skinBody.as_ref()
                    && let Some(ref eb) = sb.edgeVb
                    && sb.edgeVertCount > 0
                {
                    pass.set_vertex_buffer(0, eb.slice(..));
                    pass.draw(0..sb.edgeVertCount, 0..1);
                }
                if useSliceOverlay
                    && (drawEdges || self.skinWireframeOnly)
                    && let Some(ob) = res.sliceOverlayBody.as_ref()
                    && let Some(ref eb) = ob.edgeVb
                    && ob.edgeVertCount > 0
                {
                    pass.set_vertex_buffer(0, eb.slice(..));
                    pass.draw(0..ob.edgeVertCount, 0..1);
                }
            }

            if self.hasTranslucent && self.displayMode != DisplayMode::Wireframe && self.showCad && !onlyCutActive {
                pass.set_pipeline(&res.transparentPipeline);
                pass.set_bind_group(0, &res.sceneBindGroup, &[]);
                for body in &res.bodies {
                    if let (Some(vb), Some(ib)) = (&body.surfaceVb, &body.surfaceIb)
                        && body.surfaceIndexCount > 0
                    {
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..body.surfaceIndexCount, 0, 0..1);
                    }
                }
            }

            if includeGridAxes && self.showGrid {
                pass.set_pipeline(&res.infGridPipeline);
                pass.set_bind_group(0, &res.sceneBindGroup, &[]);
                pass.draw(0..3, 0..1);
            }

            if includeGridAxes && self.showOriginTriad {
                let triadInstances = if self.ucsIsWorld { 1u32 } else { 2u32 };
                if res.triadMeshVertCount > 0 {
                    pass.set_pipeline(&res.originMeshPipeline);
                    pass.set_bind_group(0, &res.sceneBindGroup, &[]);
                    pass.set_vertex_buffer(0, res.triadMeshVb.slice(..));
                    pass.draw(0..res.triadMeshVertCount, 0..triadInstances);
                }
                if res.triadLineVertCount > 0 {
                    pass.set_pipeline(&res.auxLinePipeline);
                    pass.set_bind_group(0, &res.sceneBindGroup, &[]);
                    pass.set_vertex_buffer(0, res.triadLineVb.slice(..));
                    pass.draw(0..res.triadLineVertCount, 0..triadInstances);
                }
            }
        };

        let captureReq = self.shared.lock().ok().and_then(|mut s| s.captureRequest.take());
        if let Some(req) = captureReq {
            let maxDim = device.limits().max_texture_dimension_2d.min(4096);
            let cw = req.width.clamp(64, maxDim);
            let ch = req.height.clamp(64, maxDim);
            let capAspect = cw as f32 / ch as f32;
            let capViewProj = req.camera.viewProjReversedZ(capAspect);
            let capInvViewProj = capViewProj.inverse();
            let capEye = req.camera.eye();
            let capR = req.camera.right();
            let capU = req.camera.up();
            let capDark = match req.background {
                CaptureBackgroundMode::Viewport => self.darkMode,
                CaptureBackgroundMode::White | CaptureBackgroundMode::Transparent => false,
            };
            let capUniform = CameraUniform {
                viewProj: capViewProj.to_cols_array_2d(),
                invViewProj: capInvViewProj.to_cols_array_2d(),
                cameraPos: [capEye.x, capEye.y, capEye.z, self.bboxRadius.max(0.25)],
                sectionPlanes: uniform.sectionPlanes,
                sectionPick: [uniform.sectionPick[0], uniform.sectionPick[1], 0.0, 0.0],
                displayParams: [
                    uniform.displayParams[0],
                    uniform.displayParams[1],
                    if capDark { 1.0 } else { 0.0 },
                    req.camera.distance,
                ],
                camRight: [capR.x, capR.y, capR.z, uniform.camRight[3]],
                camUp: [capU.x, capU.y, capU.z, uniform.camUp[3]],
                ucsOrigin: uniform.ucsOrigin,
                ucsX: uniform.ucsX,
                ucsY: uniform.ucsY,
                ucsZ: uniform.ucsZ,
            };
            queue.write_buffer(&res.camBuffer, 0, bytemuck::bytes_of(&capUniform));

            let sampleCount = res.msaaSamples;
            let capExtent = wgpu::Extent3d { width: cw, height: ch, depth_or_array_layers: 1 };
            let capColorTex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("viewport_capture_color"),
                size: capExtent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: OFFSCREEN_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let capColorView = capColorTex.create_view(&wgpu::TextureViewDescriptor::default());
            let capMsaaTex = if sampleCount > 1 {
                Some(device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("viewport_capture_msaa"),
                    size: capExtent,
                    mip_level_count: 1,
                    sample_count: sampleCount,
                    dimension: wgpu::TextureDimension::D2,
                    format: OFFSCREEN_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                }))
            } else {
                None
            };
            let capMsaaView = capMsaaTex
                .as_ref()
                .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
            let capDepthTex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("viewport_capture_depth"),
                size: capExtent,
                mip_level_count: 1,
                sample_count: sampleCount,
                dimension: wgpu::TextureDimension::D2,
                format: SCENE_DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let capDepthView = capDepthTex.create_view(&wgpu::TextureViewDescriptor::default());

            let clearCol = match req.background {
                CaptureBackgroundMode::Viewport => wgpu::Color::BLACK,
                CaptureBackgroundMode::White => wgpu::Color::WHITE,
                CaptureBackgroundMode::Transparent => wgpu::Color::TRANSPARENT,
            };
            let bytesPerRow = (cw * 4).div_ceil(256) * 256;
            let stagingBuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("viewport_capture_staging"),
                size: u64::from(bytesPerRow) * u64::from(ch),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });

            let mut capEnc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("viewport_capture_encoder"),
            });
            {
                let colorAtt = if let Some(ref mv) = capMsaaView {
                    wgpu::RenderPassColorAttachment {
                        view: mv,
                        depth_slice: None,
                        resolve_target: Some(&capColorView),
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(clearCol),
                            store: wgpu::StoreOp::Discard,
                        },
                    }
                } else {
                    wgpu::RenderPassColorAttachment {
                        view: &capColorView,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(clearCol),
                            store: wgpu::StoreOp::Store,
                        },
                    }
                };
                let mut pass = capEnc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("viewport_capture_pass"),
                    color_attachments: &[Some(colorAtt)],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &capDepthView,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0.0),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0),
                            store: wgpu::StoreOp::Discard,
                        }),
                    }),
                    ..Default::default()
                });
                encodeScenePass(
                    &mut pass,
                    req.background == CaptureBackgroundMode::Viewport,
                    true,
                    req.includeGridAndAxes,
                );
            }

            capEnc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &capColorTex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &stagingBuf,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(bytesPerRow),
                        rows_per_image: Some(ch),
                    },
                },
                capExtent,
            );
            queue.submit(std::iter::once(capEnc.finish()));

            let slice = stagingBuf.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            if let Ok(Ok(())) = rx.recv() {
                if let Ok(data) = slice.get_mapped_range() {
                    let rowBytes = (cw * 4) as usize;
                    let stride = bytesPerRow as usize;
                    let mut rgba = Vec::with_capacity(rowBytes * ch as usize);
                    for y in 0..ch as usize {
                        let start = y * stride;
                        rgba.extend_from_slice(&data[start..start + rowBytes]);
                    }
                    drop(data);
                    if let Ok(mut shared) = self.shared.lock() {
                        shared.captureResult = Some(CaptureResult { width: cw, height: ch, rgba });
                    }
                }
                stagingBuf.unmap();
            }
            queue.write_buffer(&res.camBuffer, 0, bytemuck::bytes_of(&uniform));
        }

        if needsRedraw || needsPickRender {
            queue.write_buffer(&res.camBuffer, 0, bytemuck::bytes_of(&uniform));
        }

        if let Some(targets) = &res.targets {
            if needsRedraw {
                {
                    let colorAtt = if let Some(ref msaaView) = targets.msaaColorView {
                        wgpu::RenderPassColorAttachment {
                            view: msaaView,
                            depth_slice: None,
                            resolve_target: Some(&targets.colorView),
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Discard,
                            },
                        }
                    } else {
                        wgpu::RenderPassColorAttachment {
                            view: &targets.colorView,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                        }
                    };
                    let mut pass = eguiEncoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("viewport_3d_pass"),
                        color_attachments: &[Some(colorAtt)],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &targets.msaaDepthView,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(0.0),
                                store: wgpu::StoreOp::Discard,
                            }),
                            stencil_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(0),
                                store: wgpu::StoreOp::Discard,
                            }),
                        }),
                        ..Default::default()
                    });
                    encodeScenePass(&mut pass, true, !suppressEdges, true);
                }
                res.lastRenderKey = Some(renderKey);
            }


            if (pickPx.is_some() || boxPickRect.is_some()) && res.hasSurface() {
                if needsPickRender {
                    let activeSkin = if self.showSkinMesh && !onlyCutActive {
                        res.skinBody.as_ref()
                    } else if useSliceOverlay {
                        res.sliceOverlayBody.as_ref()
                    } else {
                        None
                    };
                    let mut pickEnc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("gpu_pick_render_encoder"),
                    });
                    {
                        let mut pass = pickEnc.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("gpu_pick_pass"),
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: &targets.pickView,
                                depth_slice: None,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                    store: wgpu::StoreOp::Store,
                                },
                            })],
                            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                                view: &targets.pickDepthView,
                                depth_ops: Some(wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(0.0),
                                    store: wgpu::StoreOp::Store,
                                }),
                                stencil_ops: None,
                            }),
                            ..Default::default()
                        });
                        pass.set_pipeline(&res.pickPipeline);
                        pass.set_bind_group(0, &res.sceneBindGroup, &[]);
                        if self.showCad {
                            for body in &res.bodies {
                                if let (Some(vb), Some(ib)) = (&body.surfaceVb, &body.surfaceIb)
                                    && body.surfaceIndexCount > 0
                                {
                                    pass.set_vertex_buffer(0, vb.slice(..));
                                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                                    pass.draw_indexed(0..body.surfaceIndexCount, 0, 0..1);
                                }
                            }
                        }
                        if !self.skinWireframeOnly
                            && let Some(sb) = activeSkin
                            && let (Some(vb), Some(ib)) = (&sb.surfaceVb, &sb.surfaceIb)
                            && sb.surfaceIndexCount > 0
                        {
                            pass.set_vertex_buffer(0, vb.slice(..));
                            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                            pass.draw_indexed(0..sb.surfaceIndexCount, 0, 0..1);
                        }
                    }
                    queue.submit(std::iter::once(pickEnc.finish()));
                    res.lastPickKey = Some(pickKey);
                }


                if let Some([px, py]) = pickPx
                    && px < targets.pickW
                    && py < targets.pickH
                {
                    let mut copyEnc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("gpu_pick_copy_encoder"),
                    });
                    copyEnc.copy_texture_to_buffer(
                        wgpu::TexelCopyTextureInfo {
                            texture: &targets.pickTex,
                            mip_level: 0,
                            origin: wgpu::Origin3d { x: px, y: py, z: 0 },
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::TexelCopyBufferInfo {
                            buffer: &res.pickStaging,
                            layout: wgpu::TexelCopyBufferLayout {
                                offset: 0,
                                bytes_per_row: Some(256),
                                rows_per_image: Some(1),
                            },
                        },
                        wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                    );
                    queue.submit(std::iter::once(copyEnc.finish()));

                    let slice = res.pickStaging.slice(..4);
                    let (tx, rx) = std::sync::mpsc::channel();
                    slice.map_async(wgpu::MapMode::Read, move |r| {
                        let _ = tx.send(r);
                    });
                    let _ = device.poll(wgpu::PollType::wait_indefinitely());
                    if let Ok(Ok(())) = rx.recv() {
                        if let Ok(data) = slice.get_mapped_range() {
                            let faceId = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                            drop(data);
                            if let Ok(mut shared) = self.shared.lock() {
                                shared.pickResult = Some(faceId);
                            }
                        }
                        res.pickStaging.unmap();
                    }
                }


                if let Some([rx0, ry0, rx1, ry1]) = boxPickRect
                    && targets.pickW > 0
                    && targets.pickH > 0
                {
                    let x0 = rx0.min(rx1).min(targets.pickW - 1);
                    let x1 = rx0.max(rx1).min(targets.pickW - 1);
                    let y0 = ry0.min(ry1).min(targets.pickH - 1);
                    let y1 = ry0.max(ry1).min(targets.pickH - 1);
                    let rw = (x1 - x0 + 1).max(1);
                    let rh = (y1 - y0 + 1).max(1);
                    let bytesPerRow = (rw * 4).div_ceil(256) * 256;
                    let bufSize = u64::from(bytesPerRow) * u64::from(rh);

                    let boxStaging = device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("box_pick_staging"),
                        size: bufSize,
                        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                        mapped_at_creation: false,
                    });

                    let mut copyEnc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("gpu_box_pick_copy_encoder"),
                    });
                    copyEnc.copy_texture_to_buffer(
                        wgpu::TexelCopyTextureInfo {
                            texture: &targets.pickTex,
                            mip_level: 0,
                            origin: wgpu::Origin3d { x: x0, y: y0, z: 0 },
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::TexelCopyBufferInfo {
                            buffer: &boxStaging,
                            layout: wgpu::TexelCopyBufferLayout {
                                offset: 0,
                                bytes_per_row: Some(bytesPerRow),
                                rows_per_image: Some(rh),
                            },
                        },
                        wgpu::Extent3d { width: rw, height: rh, depth_or_array_layers: 1 },
                    );
                    queue.submit(std::iter::once(copyEnc.finish()));

                    let slice = boxStaging.slice(..);
                    let (tx, rx) = std::sync::mpsc::channel();
                    slice.map_async(wgpu::MapMode::Read, move |r| {
                        let _ = tx.send(r);
                    });
                    let _ = device.poll(wgpu::PollType::wait_indefinitely());
                    if let Ok(Ok(())) = rx.recv() {
                        if let Ok(data) = slice.get_mapped_range() {
                            let mut found = std::collections::BTreeSet::<u32>::new();
                            let stride = bytesPerRow as usize;
                            let step = if rw.saturating_mul(rh) > 400_000 { 2usize } else { 1usize };
                            let mut row = 0usize;
                            while row < rh as usize {
                                let rowOff = row * stride;
                                let mut col = 0usize;
                                while col < rw as usize {
                                    let off = rowOff + col * 4;
                                    let fid = u32::from_le_bytes([
                                        data[off],
                                        data[off + 1],
                                        data[off + 2],
                                        data[off + 3],
                                    ]);
                                    if fid != 0 {
                                        found.insert(fid);
                                    }
                                    col += step;
                                }
                                row += step;
                            }
                            drop(data);
                            if let Ok(mut shared) = self.shared.lock() {
                                shared.boxPickResult = Some(found.into_iter().collect());
                            }
                        }
                        boxStaging.unmap();
                    }
                }
            }
        }

        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        renderPass: &mut wgpu::RenderPass<'static>,
        callbackResources: &CallbackResources,
    ) {
        let Some(res) = callbackResources.get::<ViewportGpuResources>() else {
            return;
        };
        let Some(targets) = &res.targets else {
            return;
        };
        renderPass.set_pipeline(&res.blitPipeline);
        renderPass.set_bind_group(0, &targets.blitBindGroup, &[]);
        renderPass.draw(0..3, 0..1);
    }
}

fn srgbToLinear(c: u8) -> f32 {
    let s = c as f32 / 255.0;
    if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
}





fn buildShadedOriginTriad() -> (Vec<OriginTriVertex>, Vec<AuxLineVertex>) {
    let mut tris = Vec::with_capacity(640);
    let mut lines = Vec::with_capacity(48);

    let pushTri = |out: &mut Vec<OriginTriVertex>, a: glam::Vec3, b: glam::Vec3, c: glam::Vec3, n: glam::Vec3, color: [f32; 4]| {
        let na = n.normalize_or_zero().to_array();
        out.push(OriginTriVertex { pos: a.to_array(), normal: na, color });
        out.push(OriginTriVertex { pos: b.to_array(), normal: na, color });
        out.push(OriginTriVertex { pos: c.to_array(), normal: na, color });
    };


    let silver = [0.80, 0.84, 0.90, 1.0];
    let rings = 8usize;
    let slices = 14usize;
    let sr = 0.068_f32;
    for r in 0..rings {
        let th0 = std::f32::consts::PI * (r as f32 / rings as f32);
        let th1 = std::f32::consts::PI * ((r + 1) as f32 / rings as f32);
        for s in 0..slices {
            let ph0 = std::f32::consts::TAU * (s as f32 / slices as f32);
            let ph1 = std::f32::consts::TAU * ((s + 1) as f32 / slices as f32);
            let sp = |th: f32, ph: f32| {
                let v = glam::Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos());
                (v * sr, v)
            };
            let (p00, n00) = sp(th0, ph0);
            let (p10, n10) = sp(th1, ph0);
            let (p11, n11) = sp(th1, ph1);
            let (p01, n01) = sp(th0, ph1);
            tris.push(OriginTriVertex { pos: p00.to_array(), normal: n00.to_array(), color: silver });
            tris.push(OriginTriVertex { pos: p10.to_array(), normal: n10.to_array(), color: silver });
            tris.push(OriginTriVertex { pos: p11.to_array(), normal: n11.to_array(), color: silver });
            tris.push(OriginTriVertex { pos: p00.to_array(), normal: n00.to_array(), color: silver });
            tris.push(OriginTriVertex { pos: p11.to_array(), normal: n11.to_array(), color: silver });
            tris.push(OriginTriVertex { pos: p01.to_array(), normal: n01.to_array(), color: silver });
        }
    }


    let axes = [
        (glam::Vec3::X, glam::Vec3::Y, glam::Vec3::Z, [0.92, 0.30, 0.30, 1.0]),
        (glam::Vec3::Y, glam::Vec3::Z, glam::Vec3::X, [0.24, 0.80, 0.44, 1.0]),
        (glam::Vec3::Z, glam::Vec3::X, glam::Vec3::Y, [0.24, 0.62, 0.96, 1.0]),
    ];
    let segs = 12usize;
    let shaftR = 0.022_f32;
    let shaftLen = 0.80_f32;
    let coneR = 0.064_f32;
    let coneTip = 1.04_f32;

    for (axis, u, v, col) in axes {
        let tip = axis * coneTip;
        let baseC = axis * shaftLen;
        for i in 0..segs {
            let a0 = std::f32::consts::TAU * (i as f32 / segs as f32);
            let a1 = std::f32::consts::TAU * ((i + 1) as f32 / segs as f32);
            let d0 = u * a0.cos() + v * a0.sin();
            let d1 = u * a1.cos() + v * a1.sin();
            let midN = (d0 + d1).normalize_or_zero();


            let b0 = axis * 0.05 + d0 * shaftR;
            let b1 = axis * 0.05 + d1 * shaftR;
            let t0 = baseC + d0 * shaftR;
            let t1 = baseC + d1 * shaftR;
            pushTri(&mut tris, b0, b1, t1, midN, col);
            pushTri(&mut tris, b0, t1, t0, midN, col);


            let c0 = baseC + d0 * coneR;
            let c1 = baseC + d1 * coneR;
            let coneN = (midN * (coneTip - shaftLen) + axis * coneR).normalize_or_zero();
            pushTri(&mut tris, c0, c1, tip, coneN, col);
            pushTri(&mut tris, baseC, c1, c0, -axis, col);
        }
    }


    let pLen = 0.34_f32;
    let planes = [
        (glam::Vec3::X, glam::Vec3::Y, glam::Vec3::Z, [0.28, 0.64, 0.96, 0.11], [0.28, 0.64, 0.96, 0.42]),
        (glam::Vec3::Y, glam::Vec3::Z, glam::Vec3::X, [0.92, 0.34, 0.34, 0.11], [0.92, 0.34, 0.34, 0.42]),
        (glam::Vec3::Z, glam::Vec3::X, glam::Vec3::Y, [0.26, 0.80, 0.46, 0.11], [0.26, 0.80, 0.46, 0.42]),
    ];
    for (u, v, n, fill_col, line_col) in planes {
        let o = glam::Vec3::ZERO;
        let pu = u * pLen;
        let pv = v * pLen;
        let puv = pu + pv;
        pushTri(&mut tris, o, pu, puv, n, fill_col);
        pushTri(&mut tris, o, puv, pv, n, fill_col);

        lines.push(AuxLineVertex { pos: pu.to_array(), color: line_col });
        lines.push(AuxLineVertex { pos: puv.to_array(), color: line_col });
        lines.push(AuxLineVertex { pos: pv.to_array(), color: line_col });
        lines.push(AuxLineVertex { pos: puv.to_array(), color: line_col });
    }

    (tris, lines)
}

#[inline]
fn fnv1aFeed(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= b as u64;
        *hash = hash.wrapping_mul(0x100000001b3);
    }
}


#[allow(clippy::too_many_arguments)]
fn xxhashKey(
    u: &CameraUniform,
    mode: DisplayMode,
    w: u32,
    h: u32,
    suppressEdges: bool,
    showGrid: bool,
    showOriginTriad: bool,
    showCad: bool,
    showSkinMesh: bool,
    useCrinkle: bool,
    renderFlags: u8,
) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    fnv1aFeed(&mut hash, bytemuck::bytes_of(u));
    fnv1aFeed(&mut hash, &(mode as u32).to_le_bytes());
    fnv1aFeed(&mut hash, &w.to_le_bytes());
    fnv1aFeed(&mut hash, &h.to_le_bytes());
    fnv1aFeed(
        &mut hash,
        &[
            u8::from(suppressEdges),
            u8::from(showGrid),
            u8::from(showOriginTriad),
            u8::from(showCad),
            u8::from(showSkinMesh),
            u8::from(useCrinkle),
            renderFlags,
        ],
    );
    hash
}



#[allow(clippy::too_many_arguments)]
fn pickCacheKey(
    u: &CameraUniform,
    w: u32,
    h: u32,
    visEpoch: u64,
    showCad: bool,
    showSkinMesh: bool,
    useCrinkle: bool,
    pickThroughTranslucent: bool,
) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    fnv1aFeed(&mut hash, bytemuck::bytes_of(&u.viewProj));
    fnv1aFeed(&mut hash, bytemuck::bytes_of(&u.sectionPlanes));
    fnv1aFeed(&mut hash, bytemuck::bytes_of(&[u.sectionPick[0], u.sectionPick[1]]));
    fnv1aFeed(&mut hash, &w.to_le_bytes());
    fnv1aFeed(&mut hash, &h.to_le_bytes());
    fnv1aFeed(&mut hash, &visEpoch.to_le_bytes());
    fnv1aFeed(
        &mut hash,
        &[
            u8::from(showCad),
            u8::from(showSkinMesh),
            u8::from(useCrinkle),
            u8::from(pickThroughTranslucent),
        ],
    );
    hash
}
