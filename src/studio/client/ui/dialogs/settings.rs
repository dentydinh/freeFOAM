use crate::ui::dialogs::{DialogOutcome, DialogShell, DialogShellConfig};
use crate::ui::svgIcons::{SvgIcon, paintSvg};
use crate::ui::theme::{Tokens, alphaLevel};
use crate::ui::uiKit::{self, DropdownWidth, UiDensity, UiMetrics};
use egui::{Color32, CornerRadius, Grid, Modifiers, PointerButton, RichText, Stroke, Ui, vec2};
use freeFOAMProtocol::PhysicsSchemaRegistry;
use freeFOAMProtocol::{ConnectionMode, ServerStatus};
use freeFOAMProtocol::assetsCatalogGenerated::ff::assets as fb;
use std::path::PathBuf;

#[derive(Default)]
pub struct SettingsEvents {
    pub clearCache: bool,
    pub exportSchemas: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    Appearance,
    Mouse,
    Language,
    ServersWsl,
    ParaView,
    Shortcuts,
    Session,
}

impl SettingsCategory {
    pub const ALL: [Self; 7] = [
        Self::Appearance,
        Self::Mouse,
        Self::Language,
        Self::ServersWsl,
        Self::ParaView,
        Self::Shortcuts,
        Self::Session,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Mouse => "Mouse & Nav",
            Self::Language => "Language",
            Self::ServersWsl => "Servers & WSL",
            Self::ParaView => "ParaView",
            Self::Shortcuts => "Shortcuts",
            Self::Session => "Session & Cache",
        }
    }

    pub fn icon(self) -> SvgIcon {
        match self {
            Self::Appearance => SvgIcon::Palette,
            Self::Mouse => SvgIcon::Mouse,
            Self::Language => SvgIcon::Globe,
            Self::ServersWsl => SvgIcon::Server,
            Self::ParaView => SvgIcon::ExternalLink,
            Self::Shortcuts => SvgIcon::Keyboard,
            Self::Session => SvgIcon::HardDrive,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseBinding {
    pub button: PointerButton,
    pub reqCtrl: bool,
    pub reqShift: bool,
    pub reqAlt: bool,
}

impl MouseBinding {
    pub const fn new(button: PointerButton, ctrl: bool, shift: bool, alt: bool) -> Self {
        Self {
            button,
            reqCtrl: ctrl,
            reqShift: shift,
            reqAlt: alt,
        }
    }

    pub fn modsMatch(self, mods: Modifiers) -> bool {
        mods.ctrl == self.reqCtrl && mods.shift == self.reqShift && mods.alt == self.reqAlt
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseProfileSpec {
    pub orbit: MouseBinding,
    pub pan: MouseBinding,
    pub panAlt: Option<MouseBinding>,
    pub zoomDrag: Option<MouseBinding>,
    pub fitDoubleClick: PointerButton,
    pub pick: MouseBinding,
    pub pickAllowsSelectionMods: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MousePreset {
    AutoCad,
    SolidWorks,
    SpaceClaim,
    Blender,
    Rhino,
    ParaView,
}

impl MousePreset {
    pub const ALL: [Self; 6] = [
        Self::AutoCad,
        Self::SolidWorks,
        Self::SpaceClaim,
        Self::Blender,
        Self::Rhino,
        Self::ParaView,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AutoCad => "AutoCAD / Fusion",
            Self::SolidWorks => "SolidWorks / NX",
            Self::SpaceClaim => "SpaceClaim / Fluent",
            Self::Blender => "Blender",
            Self::Rhino => "Rhino",
            Self::ParaView => "ParaView / VTK",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::AutoCad => "Shift+MMB: Orbit · MMB: Pan · Ctrl+MMB / Wheel: Zoom · Dbl-MMB: Fit · LMB: Pick & Box",
            Self::SolidWorks => "MMB: Orbit · Ctrl+MMB: Pan · Shift+MMB / Wheel: Zoom · Dbl-MMB: Fit · LMB: Pick & Box",
            Self::SpaceClaim => "MMB: Orbit · Ctrl+MMB: Pan · Ctrl+RMB / Wheel: Zoom · Dbl-MMB: Fit · LMB: Pick & Box",
            Self::Blender => "MMB: Orbit · Shift+MMB: Pan · Ctrl+MMB / Wheel: Zoom · Dbl-MMB: Fit · LMB: Pick & Box",
            Self::Rhino => "RMB: Orbit · MMB: Pan · Ctrl+MMB / Wheel: Zoom · Dbl-MMB: Fit · LMB: Pick & Box",
            Self::ParaView => "LMB: Orbit · MMB / Shift+LMB: Pan · RMB / Wheel: Zoom · Dbl-RMB: Fit · Ctrl+LMB: Pick & Box",
        }
    }

    pub const fn spec(self) -> MouseProfileSpec {
        match self {
            Self::AutoCad => MouseProfileSpec {
                orbit: MouseBinding::new(PointerButton::Middle, false, true, false),
                pan: MouseBinding::new(PointerButton::Middle, false, false, false),
                panAlt: None,
                zoomDrag: Some(MouseBinding::new(PointerButton::Middle, true, false, false)),
                fitDoubleClick: PointerButton::Middle,
                pick: MouseBinding::new(PointerButton::Primary, false, false, false),
                pickAllowsSelectionMods: true,
            },
            Self::SolidWorks => MouseProfileSpec {
                orbit: MouseBinding::new(PointerButton::Middle, false, false, false),
                pan: MouseBinding::new(PointerButton::Middle, true, false, false),
                panAlt: None,
                zoomDrag: Some(MouseBinding::new(PointerButton::Middle, false, true, false)),
                fitDoubleClick: PointerButton::Middle,
                pick: MouseBinding::new(PointerButton::Primary, false, false, false),
                pickAllowsSelectionMods: true,
            },
            Self::SpaceClaim => MouseProfileSpec {
                orbit: MouseBinding::new(PointerButton::Middle, false, false, false),
                pan: MouseBinding::new(PointerButton::Middle, true, false, false),
                panAlt: None,
                zoomDrag: Some(MouseBinding::new(PointerButton::Secondary, true, false, false)),
                fitDoubleClick: PointerButton::Middle,
                pick: MouseBinding::new(PointerButton::Primary, false, false, false),
                pickAllowsSelectionMods: true,
            },
            Self::Blender => MouseProfileSpec {
                orbit: MouseBinding::new(PointerButton::Middle, false, false, false),
                pan: MouseBinding::new(PointerButton::Middle, false, true, false),
                panAlt: None,
                zoomDrag: Some(MouseBinding::new(PointerButton::Middle, true, false, false)),
                fitDoubleClick: PointerButton::Middle,
                pick: MouseBinding::new(PointerButton::Primary, false, false, false),
                pickAllowsSelectionMods: true,
            },
            Self::Rhino => MouseProfileSpec {
                orbit: MouseBinding::new(PointerButton::Secondary, false, false, false),
                pan: MouseBinding::new(PointerButton::Middle, false, false, false),
                panAlt: None,
                zoomDrag: Some(MouseBinding::new(PointerButton::Middle, true, false, false)),
                fitDoubleClick: PointerButton::Middle,
                pick: MouseBinding::new(PointerButton::Primary, false, false, false),
                pickAllowsSelectionMods: true,
            },
            Self::ParaView => MouseProfileSpec {
                orbit: MouseBinding::new(PointerButton::Primary, false, false, false),
                pan: MouseBinding::new(PointerButton::Middle, false, false, false),
                panAlt: Some(MouseBinding::new(PointerButton::Primary, false, true, false)),
                zoomDrag: Some(MouseBinding::new(PointerButton::Secondary, false, false, false)),
                fitDoubleClick: PointerButton::Secondary,
                pick: MouseBinding::new(PointerButton::Primary, true, false, false),
                pickAllowsSelectionMods: false,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GraphicsBackendPref {
    #[default]
    Auto,
    Dx12,
    Vulkan,
}

impl GraphicsBackendPref {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Dx12, Self::Vulkan];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Primary)",
            Self::Dx12 => "DirectX 12",
            Self::Vulkan => "Vulkan",
        }
    }

    pub fn asKey(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Dx12 => "dx12",
            Self::Vulkan => "vulkan",
        }
    }

    pub fn fromKey(key: &str) -> Self {
        match key {
            "dx12" => Self::Dx12,
            "vulkan" => Self::Vulkan,
            _ => Self::Auto,
        }
    }

    pub fn toWgpuBackends(self) -> wgpu::Backends {
        match self {
            Self::Auto => wgpu::Backends::PRIMARY,
            Self::Dx12 => wgpu::Backends::DX12,
            Self::Vulkan => wgpu::Backends::VULKAN,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GraphicsPowerPref {
    #[default]
    HighPerformance,
    LowPower,
    SoftwareCpu,
}

impl GraphicsPowerPref {
    pub const ALL: [Self; 3] = [Self::HighPerformance, Self::LowPower, Self::SoftwareCpu];

    pub fn label(self) -> &'static str {
        match self {
            Self::HighPerformance => "High Performance (Discrete GPU)",
            Self::LowPower => "Low Power (Integrated GPU)",
            Self::SoftwareCpu => "Software Fallback (CPU)",
        }
    }

    pub fn asKey(self) -> &'static str {
        match self {
            Self::HighPerformance => "highPerformance",
            Self::LowPower => "lowPower",
            Self::SoftwareCpu => "softwareCpu",
        }
    }

    pub fn fromKey(key: &str) -> Self {
        match key {
            "lowPower" => Self::LowPower,
            "softwareCpu" => Self::SoftwareCpu,
            _ => Self::HighPerformance,
        }
    }

    pub fn toWgpuPower(self) -> wgpu::PowerPreference {
        match self {
            Self::HighPerformance => wgpu::PowerPreference::HighPerformance,
            Self::LowPower => wgpu::PowerPreference::LowPower,
            Self::SoftwareCpu => wgpu::PowerPreference::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GraphicsPresentMode {
    #[default]
    AutoNoVsync,
    AutoVsync,
    Mailbox,
}

impl GraphicsPresentMode {
    pub const ALL: [Self; 3] = [Self::AutoNoVsync, Self::AutoVsync, Self::Mailbox];

    pub fn label(self) -> &'static str {
        match self {
            Self::AutoNoVsync => "Auto No-VSync (Lowest Latency)",
            Self::AutoVsync => "Auto VSync (Tear-Free)",
            Self::Mailbox => "Mailbox (Triple Buffered)",
        }
    }

    pub fn asKey(self) -> &'static str {
        match self {
            Self::AutoNoVsync => "autoNoVsync",
            Self::AutoVsync => "autoVsync",
            Self::Mailbox => "mailbox",
        }
    }

    pub fn fromKey(key: &str) -> Self {
        match key {
            "autoVsync" => Self::AutoVsync,
            "mailbox" => Self::Mailbox,
            _ => Self::AutoNoVsync,
        }
    }

    pub fn toWgpuPresentMode(self) -> wgpu::PresentMode {
        match self {
            Self::AutoNoVsync => wgpu::PresentMode::AutoNoVsync,
            Self::AutoVsync => wgpu::PresentMode::AutoVsync,
            Self::Mailbox => wgpu::PresentMode::Mailbox,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InteractiveEdgeMode {
    #[default]
    Auto,
    AlwaysHide,
    Off,
}

impl InteractiveEdgeMode {
    pub const ALL: [Self; 3] = [Self::Auto, Self::AlwaysHide, Self::Off];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (> Threshold)",
            Self::AlwaysHide => "Always Hide While Orbiting",
            Self::Off => "Off (Always Show Edges)",
        }
    }

    pub fn asKey(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::AlwaysHide => "alwaysHide",
            Self::Off => "off",
        }
    }

    pub fn fromKey(key: &str) -> Self {
        match key {
            "alwaysHide" => Self::AlwaysHide,
            "off" => Self::Off,
            _ => Self::Auto,
        }
    }

    pub fn code(self) -> u8 {
        match self {
            Self::Auto => 0,
            Self::AlwaysHide => 1,
            Self::Off => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LightingMode {
    #[default]
    StudioPbr,
    FastFlat,
}

impl LightingMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::StudioPbr => "Studio 3-Point PBR",
            Self::FastFlat => "Fast Flat Shaded",
        }
    }

    pub fn asKey(self) -> &'static str {
        match self {
            Self::StudioPbr => "studioPbr",
            Self::FastFlat => "fastFlat",
        }
    }

    pub fn fromKey(key: &str) -> Self {
        match key {
            "fastFlat" => Self::FastFlat,
            _ => Self::StudioPbr,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GraphicsSettings {
    pub msaaSamples: u32,
    pub renderScale: f32,
    pub interactiveScaleDrop: bool,
    pub interactiveEdgeMode: InteractiveEdgeMode,
    pub edgeHideThreshold: usize,
    pub lightingMode: LightingMode,
    pub backendPref: GraphicsBackendPref,
    pub powerPref: GraphicsPowerPref,
    pub presentMode: GraphicsPresentMode,
    pub maxFrameLatency: usize,
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self {
            msaaSamples: 4,
            renderScale: 1.0,
            interactiveScaleDrop: false,
            interactiveEdgeMode: InteractiveEdgeMode::Auto,
            edgeHideThreshold: 1_200_000,
            lightingMode: LightingMode::StudioPbr,
            backendPref: GraphicsBackendPref::Auto,
            powerPref: GraphicsPowerPref::HighPerformance,
            presentMode: GraphicsPresentMode::AutoNoVsync,
            maxFrameLatency: 1,
        }
    }
}

impl GraphicsSettings {
    pub fn sanitized(mut self) -> Self {
        self.msaaSamples = if self.msaaSamples >= 4 { 4 } else { 1 };
        self.renderScale = if !self.renderScale.is_finite() {
            1.0
        } else if self.renderScale < 0.625 {
            0.5
        } else if self.renderScale < 0.875 {
            0.75
        } else {
            1.0
        };
        self.edgeHideThreshold = self.edgeHideThreshold.clamp(100_000, 20_000_000);
        self.maxFrameLatency = self.maxFrameLatency.clamp(1, 2);
        self
    }

    pub fn requiresRestartComparedTo(&self, boot: &Self) -> bool {
        self.backendPref != boot.backendPref
            || self.powerPref != boot.powerPref
            || self.presentMode != boot.presentMode
            || self.maxFrameLatency != boot.maxFrameLatency
    }

    pub fn configFilePath() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(std::env::temp_dir);
        base.join("freeFOAM").join("freefoamSettings.ffb")
    }

    pub fn loadFromDisk() -> Self {
        let path = Self::configFilePath();
        let Ok(bytes) = std::fs::read(path) else {
            return Self::default();
        };
        let Ok(root) = flatbuffers::root::<fb::AssetsCatalogRoot>(&bytes) else {
            return Self::default();
        };
        let Some(g) = root.graphicsSettings() else {
            return Self::default();
        };
        Self {
            msaaSamples: g.msaaSamples(),
            renderScale: g.renderScale(),
            interactiveScaleDrop: g.interactiveScaleDrop(),
            interactiveEdgeMode: InteractiveEdgeMode::fromKey(g.interactiveEdgeMode().unwrap_or("auto")),
            edgeHideThreshold: g.edgeHideThreshold() as usize,
            lightingMode: LightingMode::fromKey(g.lightingMode().unwrap_or("studioPbr")),
            backendPref: GraphicsBackendPref::fromKey(g.backendPref().unwrap_or("auto")),
            powerPref: GraphicsPowerPref::fromKey(g.powerPref().unwrap_or("highPerformance")),
            presentMode: GraphicsPresentMode::fromKey(g.presentMode().unwrap_or("autoNoVsync")),
            maxFrameLatency: g.maxFrameLatency() as usize,
        }
        .sanitized()
    }

    pub fn loadParaviewPathFromDisk() -> String {
        let path = Self::configFilePath();
        let Ok(bytes) = std::fs::read(path) else {
            return String::new();
        };
        let Ok(root) = flatbuffers::root::<fb::AssetsCatalogRoot>(&bytes) else {
            return String::new();
        };
        root.graphicsSettings()
            .and_then(|g| g.paraviewPath())
            .unwrap_or("")
            .to_string()
    }

    pub fn saveWithParaviewPath(&self, paraviewPath: &str) {
        let path = Self::configFilePath();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let s = self.clone().sanitized();
        let mut fbb = flatbuffers::FlatBufferBuilder::with_capacity(320);
        let backendPref = fbb.create_string(s.backendPref.asKey());
        let powerPref = fbb.create_string(s.powerPref.asKey());
        let presentMode = fbb.create_string(s.presentMode.asKey());
        let interactiveEdgeMode = fbb.create_string(s.interactiveEdgeMode.asKey());
        let lightingMode = fbb.create_string(s.lightingMode.asKey());
        let pvStr = fbb.create_string(paraviewPath);
        let gs = fb::GraphicsSettingsAsset::create(
            &mut fbb,
            &fb::GraphicsSettingsAssetArgs {
                backendPref: Some(backendPref),
                powerPref: Some(powerPref),
                presentMode: Some(presentMode),
                msaaSamples: s.msaaSamples,
                renderScale: s.renderScale,
                interactiveScaleDrop: s.interactiveScaleDrop,
                interactiveEdgeMode: Some(interactiveEdgeMode),
                edgeHideThreshold: s.edgeHideThreshold as u64,
                lightingMode: Some(lightingMode),
                maxFrameLatency: s.maxFrameLatency as u32,
                paraviewPath: Some(pvStr),
            },
        );
        let root = fb::AssetsCatalogRoot::create(
            &mut fbb,
            &fb::AssetsCatalogRootArgs {
                graphicsSettings: Some(gs),
                ..Default::default()
            },
        );
        fbb.finish(root, None);
        let _ = std::fs::write(path, fbb.finished_data());
    }

    pub fn saveToDisk(&self) {
        let pv = Self::loadParaviewPathFromDisk();
        self.saveWithParaviewPath(&pv);
    }
}

#[derive(Debug, Clone, Default)]
pub struct AdapterSummary {
    pub name: String,
    pub deviceType: String,
    pub backend: String,
    pub driver: String,
    pub driverInfo: String,
    pub vendor: u32,
    pub device: u32,
    pub isActive: bool,
}

#[derive(Debug, Clone)]
pub struct GpuDiagnosticsSnapshot {
    pub activeName: String,
    pub activeDeviceType: String,
    pub activeDeviceKind: u8,
    pub activeBackend: String,
    pub activeDriver: String,
    pub activeDriverInfo: String,
    pub activeVendor: u32,
    pub activeDevice: u32,
    pub supportsMsaa4: bool,
    pub maxBufferSize: u64,
    pub maxTextureDimension2d: u32,
    pub maxStorageBufferBindingSize: u64,
    pub availableAdapters: Vec<AdapterSummary>,
}

impl Default for GpuDiagnosticsSnapshot {
    fn default() -> Self {
        Self {
            activeName: "Unavailable".into(),
            activeDeviceType: "Other".into(),
            activeDeviceKind: 2,
            activeBackend: "Unknown".into(),
            activeDriver: String::new(),
            activeDriverInfo: String::new(),
            activeVendor: 0,
            activeDevice: 0,
            supportsMsaa4: true,
            maxBufferSize: 0,
            maxTextureDimension2d: 0,
            maxStorageBufferBindingSize: 0,
            availableAdapters: Vec::new(),
        }
    }
}

impl GpuDiagnosticsSnapshot {
    pub fn fromRenderState(rs: &egui_wgpu::RenderState) -> Self {
        let info = rs.adapter.get_info();
        let limits = rs.device.limits();
        let fmtFeat = rs
            .adapter
            .get_texture_format_features(wgpu::TextureFormat::Rgba8UnormSrgb);
        let supportsMsaa4 = fmtFeat
            .flags
            .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4);
        let activeDeviceKind = match info.device_type {
            wgpu::DeviceType::DiscreteGpu => 0,
            wgpu::DeviceType::IntegratedGpu => 1,
            _ => 2,
        };
        let availableAdapters = rs
            .available_adapters
            .iter()
            .map(|a| {
                let ai = a.get_info();
                let isActive = ai.name == info.name
                    && ai.backend == info.backend
                    && ai.vendor == info.vendor
                    && ai.device == info.device;
                AdapterSummary {
                    name: ai.name,
                    deviceType: format!("{:?}", ai.device_type),
                    backend: format!("{:?}", ai.backend),
                    driver: ai.driver,
                    driverInfo: ai.driver_info,
                    vendor: ai.vendor,
                    device: ai.device,
                    isActive,
                }
            })
            .collect();
        Self {
            activeName: info.name,
            activeDeviceType: format!("{:?}", info.device_type),
            activeDeviceKind,
            activeBackend: format!("{:?}", info.backend),
            activeDriver: info.driver,
            activeDriverInfo: info.driver_info,
            activeVendor: info.vendor,
            activeDevice: info.device,
            supportsMsaa4,
            maxBufferSize: limits.max_buffer_size,
            maxTextureDimension2d: limits.max_texture_dimension_2d,
            maxStorageBufferBindingSize: limits.max_storage_buffer_binding_size,
            availableAdapters,
        }
    }
}

fn defaultCacheDir() -> String {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_CACHE_HOME"))
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("freeFOAM").join("cache").display().to_string()
}

#[derive(Debug, Clone)]
pub struct AppSettings {
    pub darkMode: bool,
    pub uiZoom: f32,
    pub uiDensityK: f32,
    pub paletteGridCols: usize,
    pub paletteMaxVisibleRows: usize,
    pub mousePreset: MousePreset,
    pub orbitSensitivity: f32,
    pub invertZoom: bool,
    pub language: String,
    pub connectionMode: ConnectionMode,
    pub remoteSshTarget: String,
    pub remoteLanHost: String,
    pub enginePort: u16,
    pub computePort: u16,
    pub engineToken: String,
    pub engineThreads: usize,
    pub idleUnloadMin: u32,
    pub wslDistro: String,
    pub reclaimWslOnExit: bool,
    pub paraviewPath: String,
    pub autoSaveSession: bool,
    pub cacheDir: String,
    pub graphics: GraphicsSettings,
}

impl AppSettings {
    pub fn resolvedEndpoints(&self) -> (String, String, Option<String>) {
        match self.connectionMode {
            ConnectionMode::Local => (
                format!("http://127.0.0.1:{}", self.enginePort),
                format!("http://127.0.0.1:{}", self.computePort),
                None,
            ),
            ConnectionMode::RemoteSsh => {
                let target = self.remoteSshTarget.trim().to_string();
                (
                    format!("http://127.0.0.1:{}", self.enginePort),
                    format!("http://127.0.0.1:{}", self.computePort),
                    if target.is_empty() { None } else { Some(target) },
                )
            }
            ConnectionMode::RemoteLan => {
                let host = self.remoteLanHost.trim();
                let h = if host.is_empty() { "127.0.0.1" } else { host };
                (
                    format!("http://{h}:{}", self.enginePort),
                    format!("http://{h}:{}", self.computePort),
                    None,
                )
            }
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            darkMode: true,
            uiZoom: 1.0,
            uiDensityK: uiKit::UI_DENSITY_STANDARD,
            paletteGridCols: 3,
            paletteMaxVisibleRows: 8,
            mousePreset: MousePreset::AutoCad,
            orbitSensitivity: 1.0,
            invertZoom: false,
            language: "en_US".into(),
            connectionMode: ConnectionMode::Local,
            remoteSshTarget: String::new(),
            remoteLanHost: String::new(),
            enginePort: 12346,
            computePort: 12345,
            engineToken: String::new(),
            engineThreads: 0,
            idleUnloadMin: 30,
            wslDistro: String::new(),
            reclaimWslOnExit: false,
            paraviewPath: GraphicsSettings::loadParaviewPathFromDisk(),
            autoSaveSession: true,
            cacheDir: defaultCacheDir(),
            graphics: GraphicsSettings::loadFromDisk(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn showSettingsWindow(
    ctx: &egui::Context,
    tokens: Tokens,
    open: &mut bool,
    activeCat: &mut SettingsCategory,
    settings: &mut AppSettings,
    servers: &mut ServerStatus,
    etagHex: &str,
    activeCaseDir: Option<&str>,
    activeCacheDir: &str,
    discoveredWslDistros: &[String],
) -> SettingsEvents {
    let mut events = SettingsEvents::default();
    if !*open {
        return events;
    }

    let screen = ctx.content_rect();
    let mut cfg = DialogShellConfig::modal("ff_settings_dialog_v2", "freeFOAM Settings", SvgIcon::Cog);
    cfg.subtitle = Some("Preferences, Engine Daemon, WSL2 & Cache");
    cfg.width = (screen.width() * 0.48).clamp(580.0, 760.0);
    cfg.maxBodyHeight = (screen.height() * 0.56).clamp(340.0, 500.0);
    cfg.primaryLabel = "Done";
    cfg.showCancel = false;
    cfg.extraLabel = Some("Reset Defaults");

    let outcome = DialogShell::show(ctx, tokens, &cfg, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Form);
        let availW = ui.available_width();
        let sidebarW = (availW * 0.24).clamp(m.ctrlH * 5.2, m.ctrlH * 6.8);
        let contentW = (availW - sidebarW - m.gapX * 3.0).max(m.ctrlH * 10.0);

        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(sidebarW);
                ui.spacing_mut().item_spacing.y = m.x;
                for cat in SettingsCategory::ALL {
                    let sel = *activeCat == cat;
                    let fill = if sel {
                        tokens.accentFill(alphaLevel(2))
                    } else {
                        Color32::TRANSPARENT
                    };
                    let stroke = if sel {
                        Stroke::new(1.0, tokens.accent)
                    } else {
                        Stroke::NONE
                    };
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(sidebarW, m.ctrlH), egui::Sense::click());
                    let bg = if sel {
                        fill
                    } else if resp.hovered() {
                        tokens.hover
                    } else {
                        Color32::TRANSPARENT
                    };
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(m.radius), bg);
                    if stroke != Stroke::NONE {
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(m.radius),
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                    }
                    let fg = if sel {
                        tokens.accent
                    } else {
                        tokens.textPrimary
                    };
                    let icR = egui::Rect::from_center_size(
                        egui::pos2(rect.left() + m.padX + m.iconS * 0.5, rect.center().y),
                        vec2(m.iconS, m.iconS),
                    );
                    paintSvg(ui.painter(), icR, cat.icon(), fg);
                    let galley = ui
                        .painter()
                        .layout_no_wrap(cat.label().to_string(), m.font(), fg);
                    ui.painter().galley(
                        egui::pos2(
                            icR.right() + m.gapX,
                            (rect.center().y - galley.size().y * 0.5).round(),
                        ),
                        galley,
                        fg,
                    );
                    if resp.clicked() {
                        *activeCat = cat;
                    }
                }
            });

            ui.separator();

            ui.vertical(|ui| {
                ui.set_min_width(contentW);
                ui.set_width(contentW);
                match *activeCat {
                    SettingsCategory::Appearance => showTabAppearance(ui, tokens, settings),
                    SettingsCategory::Mouse => showTabMouse(ui, tokens, settings),
                    SettingsCategory::Language => showTabLanguage(ui, tokens, settings),
                    SettingsCategory::ServersWsl => {
                        showTabServersWsl(ui, tokens, settings, servers, discoveredWslDistros)
                    }
                    SettingsCategory::ParaView => showTabParaview(ui, tokens, settings),
                    SettingsCategory::Shortcuts => showTabShortcuts(ui, tokens),
                    SettingsCategory::Session => {
                        events = showTabSession(
                            ui,
                            tokens,
                            settings,
                            etagHex,
                            activeCaseDir,
                            activeCacheDir,
                        );
                    }
                }
            });
        });
    });

    match outcome {
        DialogOutcome::Apply | DialogOutcome::Cancel | DialogOutcome::Closed => {
            *open = false;
        }
        DialogOutcome::Extra => {
            *settings = AppSettings::default();
        }
        DialogOutcome::None | DialogOutcome::TogglePopout | DialogOutcome::FooterAction(_) => {}
    }

    events
}

fn showTabAppearance(ui: &mut Ui, tokens: Tokens, s: &mut AppSettings) {
    let x = uiKit::uiUnit(ui.text_style_height(&egui::TextStyle::Body));
    uiKit::sectionHeader(ui, tokens, SvgIcon::Palette, "Appearance & Display Scale");
    uiKit::card(ui, tokens, |ui| {
        uiKit::formGrid(ui, "set_app_grid", |ui| {
            uiKit::formRow(ui, tokens, "Color Theme", "", |ui, m| {
                uiKit::segmentedTabs(
                    ui,
                    tokens,
                    m,
                    &[(true, "Dark Slate"), (false, "Light Neutral")],
                    &mut s.darkMode,
                    false,
                );
            });

            uiKit::formRow(ui, tokens, "UI Zoom Scale", "", |ui, m| {
                let mut zoomF64 = s.uiZoom as f64;
                if uiKit::dragF64(
                    ui,
                    tokens,
                    m,
                    &mut zoomF64,
                    0.0,
                    0.85..=1.35,
                    "",
                    "x",
                    2,
                    "UI zoom factor (0.85..1.35)",
                ) {
                    s.uiZoom = zoomF64 as f32;
                }
                if uiKit::pillBtn(ui, tokens, m, "1.0x", None, None, "Reset zoom to 100%")
                    .clicked()
                {
                    s.uiZoom = 1.0;
                }
            });

            uiKit::formRow(ui, tokens, "Control Density", "", |ui, m| {
                uiKit::segmentedTabs(
                    ui,
                    tokens,
                    m,
                    &[
                        (uiKit::UI_DENSITY_COMPACT, "Compact (5.0x)"),
                        (uiKit::UI_DENSITY_STANDARD, "Standard (5.5x)"),
                        (uiKit::UI_DENSITY_COMFORTABLE, "Comfortable (6.0x)"),
                    ],
                    &mut s.uiDensityK,
                    false,
                );
            });
        });
    });

    ui.add_space(2.0 * x);
    uiKit::sectionHeader(ui, tokens, SvgIcon::PatternGrid, "Tool Utilities Grid");
    uiKit::card(ui, tokens, |ui| {
        uiKit::formGrid(ui, "set_palette_grid", |ui| {
            uiKit::formRow(ui, tokens, "Columns per Row (c)", "", |ui, m| {
                uiKit::dragUsize(
                    ui,
                    tokens,
                    m,
                    &mut s.paletteGridCols,
                    2..=6,
                    "",
                    " cols",
                    "Number of icon tiles per row in Tool Palette (2..6)",
                );
                if uiKit::pillBtn(ui, tokens, m, "3", None, None, "Default 3 columns").clicked() {
                    s.paletteGridCols = 3;
                }
            });

            uiKit::formRow(ui, tokens, "Max Visible Rows (r)", "", |ui, m| {
                uiKit::dragUsize(
                    ui,
                    tokens,
                    m,
                    &mut s.paletteMaxVisibleRows,
                    4..=12,
                    "",
                    " rows",
                    "Maximum visible tile rows before scroll activates (4..12)",
                );
                if uiKit::pillBtn(ui, tokens, m, "8", None, None, "Default 8 rows").clicked() {
                    s.paletteMaxVisibleRows = 8;
                }
            });
        });
    });

    ui.add_space(2.0 * x);
    uiKit::card(ui, tokens, |ui| {
        uiKit::row(ui, UiDensity::Form, |ui, m| {
            uiKit::rowLabel(
                ui,
                tokens,
                m,
                "Active Palette",
                tokens.textMuted,
                false,
                false,
                false,
            );
            let swS = (m.ctrlH * 0.56).round().clamp(11.0, 15.0);
            for (name, col) in [
                ("Surface", tokens.panelBg),
                ("Card", tokens.cardBg),
                ("Accent", tokens.accent),
                ("OK", tokens.ok),
                ("Warn", tokens.warn),
            ] {
                let (r, _) = ui.allocate_exact_size(vec2(swS, m.ctrlH), egui::Sense::hover());
                let sr = egui::Rect::from_center_size(r.center(), vec2(swS, swS));
                ui.painter().rect_filled(sr, CornerRadius::same(3), col);
                ui.painter().rect_stroke(
                    sr,
                    CornerRadius::same(3),
                    Stroke::new(1.0, tokens.border),
                    egui::StrokeKind::Inside,
                );
                uiKit::rowLabel(ui, tokens, m, name, tokens.textMuted, false, false, false);
            }
        });
    });
}

fn showTabMouse(ui: &mut Ui, tokens: Tokens, s: &mut AppSettings) {
    let x = uiKit::uiUnit(ui.text_style_height(&egui::TextStyle::Body));
    uiKit::sectionHeader(ui, tokens, SvgIcon::Mouse, "Mouse & 3D Viewport Navigation");
    uiKit::card(ui, tokens, |ui| {
        uiKit::formGrid(ui, "set_mouse_grid", |ui| {
            uiKit::formRow(ui, tokens, "Navigation Preset", "", |ui, m| {
                uiKit::dropdown(
                    ui,
                    tokens,
                    m,
                    "mouse_preset_dd",
                    s.mousePreset.label(),
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for p in MousePreset::ALL {
                            if uiKit::dropdownItem(ui, tokens, dm, s.mousePreset == p, p.label())
                            {
                                s.mousePreset = p;
                            }
                        }
                    },
                );
            });

            uiKit::formRow(ui, tokens, "Orbit Sensitivity", "", |ui, m| {
                let mut sensF64 = s.orbitSensitivity as f64;
                if uiKit::dragF64(
                    ui,
                    tokens,
                    m,
                    &mut sensF64,
                    0.0,
                    0.3..=2.5,
                    "",
                    "x",
                    2,
                    "Camera orbit sensitivity (0.3..2.5)",
                ) {
                    s.orbitSensitivity = sensF64 as f32;
                }
            });

            uiKit::formRowCheckbox(
                ui,
                tokens,
                "Zoom Wheel",
                &mut s.invertZoom,
                "Invert scroll-wheel zoom direction",
            );
        });
    });

    ui.add_space(1.5 * x);
    uiKit::statusBanner(
        ui,
        tokens,
        uiKit::BannerKind::Info,
        s.mousePreset.label(),
        Some(s.mousePreset.hint()),
    );
}

fn showTabLanguage(ui: &mut Ui, tokens: Tokens, s: &mut AppSettings) {
    let x = uiKit::uiUnit(ui.text_style_height(&egui::TextStyle::Body));
    uiKit::sectionHeader(ui, tokens, SvgIcon::Globe, "Interface Language");
    let locales = crate::ui::i18n::availableLocales();
    uiKit::card(ui, tokens, |ui| {
        for (code, label) in locales {
            let txt = format!("{label} ({code})");
            uiKit::row(ui, UiDensity::Form, |ui, _| {
                ui.radio_value(&mut s.language, code.clone(), txt);
            });
        }
    });
    ui.add_space(1.5 * x);
    ui.label(
        RichText::new(
            "External TOML language & guide packs load automatically from assets/i18n/ without rebuilding.",
        )
        .size(UiMetrics::forUi(ui, UiDensity::Form).fontSz)
        .color(tokens.textMuted),
    );
}

fn showTabServersWsl(
    ui: &mut Ui,
    tokens: Tokens,
    s: &mut AppSettings,
    servers: &mut ServerStatus,
    discoveredWslDistros: &[String],
) {
    uiKit::sectionHeader(
        ui,
        tokens,
        SvgIcon::Server,
        "freeFOAMEngine & WSL2 / OpenFOAM Connection",
    );
    uiKit::card(ui, tokens, |ui| {
        uiKit::formGrid(ui, "set_srv_grid", |ui| {
            uiKit::formRow(ui, tokens, "Connection Mode", "", |ui, m| {
                uiKit::dropdown(
                    ui,
                    tokens,
                    m,
                    "set_conn_mode_dd",
                    s.connectionMode.label(),
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for mode in ConnectionMode::ALL {
                            if uiKit::dropdownItem(
                                ui,
                                tokens,
                                dm,
                                s.connectionMode == mode,
                                mode.label(),
                            ) {
                                s.connectionMode = mode;
                            }
                        }
                    },
                );
            });

            match s.connectionMode {
                ConnectionMode::Local => {}
                ConnectionMode::RemoteSsh => {
                    uiKit::formRow(ui, tokens, "SSH Target (user@IP)", "", |ui, m| {
                        uiKit::textInput(
                            ui,
                            tokens,
                            m,
                            &mut s.remoteSshTarget,
                            ui.available_width(),
                            "e.g. user@192.168.1.50",
                        );
                    });
                }
                ConnectionMode::RemoteLan => {
                    uiKit::formRow(ui, tokens, "Remote Host / IP", "", |ui, m| {
                        uiKit::textInput(
                            ui,
                            tokens,
                            m,
                            &mut s.remoteLanHost,
                            ui.available_width(),
                            "e.g. 192.168.1.50 or compute-host",
                        );
                    });
                    uiKit::formRow(ui, tokens, "Auth Token (optional)", "", |ui, m| {
                        uiKit::passwordInput(
                            ui,
                            tokens,
                            m,
                            &mut s.engineToken,
                            ui.available_width(),
                            "X-FreeFOAM-Token",
                        );
                    });
                }
            }

            uiKit::formRow(ui, tokens, "Ports (Engine / WSL2)", "", |ui, m| {
                let mut ep = s.enginePort as usize;
                let mut cp = s.computePort as usize;
                if uiKit::dragUsize(ui, tokens, m, &mut ep, 1025..=65535, "", "", "Engine port") {
                    s.enginePort = ep as u16;
                }
                uiKit::rowLabel(ui, tokens, m, "/", tokens.textMuted, false, false, false);
                if uiKit::dragUsize(ui, tokens, m, &mut cp, 1025..=65535, "", "", "Compute port") {
                    s.computePort = cp as u16;
                }
            });

            let (eUrl, cUrl, _) = s.resolvedEndpoints();
            servers.cadServerUrl = eUrl;
            servers.computeServerUrl = cUrl;

            let (eTxt, eCol) = if servers.cadConnected {
                let vtkTag = if servers.vtkEnabled {
                    if servers.vtkParallel {
                        "VTK+SHM"
                    } else {
                        "VTK"
                    }
                } else {
                    "CAD-only"
                };
                (
                    format!("Connected ({vtkTag}, {}T)", servers.smpThreads),
                    tokens.ok,
                )
            } else {
                ("Standby (Offline)".into(), tokens.warn)
            };
            uiKit::formRowReadonly(ui, tokens, "freeFOAMEngine", &eTxt, Some(eCol), false);

            let (cTxt, cCol) = if servers.computeConnected {
                ("Connected", tokens.ok)
            } else {
                ("Standby (Offline)", tokens.warn)
            };
            uiKit::formRowReadonly(ui, tokens, "WSL2 / OpenFOAM", cTxt, Some(cCol), false);

            uiKit::formRow(ui, tokens, "Engine Threads (0=Auto)", "", |ui, m| {
                let maxT = servers.maxThreads.max(64);
                uiKit::dragUsize(
                    ui,
                    tokens,
                    m,
                    &mut s.engineThreads,
                    0..=maxT,
                    "",
                    "",
                    "0 = sync decomposeParDict",
                );
                uiKit::chip(ui, tokens, m, "0 = decomposeParDict", uiKit::ChipTone::Muted);
            });

            uiKit::formRow(ui, tokens, "Idle Mesh Unload", "", |ui, m| {
                let mut mins = s.idleUnloadMin as usize;
                if uiKit::dragUsize(ui, tokens, m, &mut mins, 0..=240, "", " min", "") {
                    s.idleUnloadMin = mins as u32;
                }
            });

            uiKit::formRow(ui, tokens, "WSL2 Distro (Local)", "", |ui, m| {
                if !discoveredWslDistros.is_empty() {
                    let curLbl = if s.wslDistro.trim().is_empty() {
                        "Auto-detect (default)".to_string()
                    } else {
                        s.wslDistro.clone()
                    };
                    uiKit::dropdown(
                        ui,
                        tokens,
                        m,
                        "ff_settings_wsl_distro_dd",
                        &curLbl,
                        uiKit::DropdownWidth::Fill,
                        |ui, dm| {
                            if uiKit::dropdownItem(ui, tokens, dm, s.wslDistro.trim().is_empty(), "Auto-detect (default)") {
                                s.wslDistro.clear();
                            }
                            for d in discoveredWslDistros {
                                if uiKit::dropdownItem(ui, tokens, dm, s.wslDistro == *d, d) {
                                    s.wslDistro = d.clone();
                                }
                            }
                        },
                    );
                } else {
                    uiKit::textInput(
                        ui,
                        tokens,
                        m,
                        &mut s.wslDistro,
                        ui.available_width(),
                        "Auto-detect default WSL2 distro if blank",
                    );
                }
            });

            uiKit::formRowCheckbox(
                ui,
                tokens,
                "WSL Memory",
                &mut s.reclaimWslOnExit,
                "Reclaim WSL2 memory on exit",
            );
        });
    });
}

fn showTabParaview(ui: &mut Ui, tokens: Tokens, s: &mut AppSettings) {
    let x = uiKit::uiUnit(ui.text_style_height(&egui::TextStyle::Body));
    let mut pathsChanged = false;
    uiKit::sectionHeader(
        ui,
        tokens,
        SvgIcon::ExternalLink,
        "ParaView 1-Click Post-Processing",
    );
    uiKit::card(ui, tokens, |ui| {
        uiKit::row(ui, UiDensity::Form, |ui, m| {
            uiKit::rowLabel(ui, tokens, m, "paraview.exe", tokens.textMuted, false, false, false);
            let inputW = (ui.available_width() - m.ctrlH * 4.5).max(120.0);
            if uiKit::textInput(
                ui,
                tokens,
                m,
                &mut s.paraviewPath,
                inputW,
                "Select paraview.exe via Browse...",
            )
            .changed()
            {
                pathsChanged = true;
            }
            if uiKit::pillBtn(
                ui,
                tokens,
                m,
                "Browse...",
                Some(SvgIcon::FolderOpen),
                None,
                "Locate ParaView executable",
            )
            .clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("Executable", &["exe"])
                    .pick_file()
            {
                s.paraviewPath = p.display().to_string();
                pathsChanged = true;
            }
        });
    });
    if pathsChanged {
        s.graphics.saveWithParaviewPath(&s.paraviewPath);
    }
    ui.add_space(1.5 * x);
    ui.label(
        RichText::new(
            "Used by Simulation -> Open in ParaView to open case.foam for heavy volume post-processing.",
        )
        .size(UiMetrics::forUi(ui, UiDensity::Form).fontSz)
        .color(tokens.textMuted),
    );
}

fn showTabShortcuts(ui: &mut Ui, tokens: Tokens) {
    let fm = UiMetrics::forUi(ui, UiDensity::Form);
    uiKit::sectionHeader(ui, tokens, SvgIcon::Keyboard, "Keyboard & Viewport Shortcuts");
    uiKit::card(ui, tokens, |ui| {
        Grid::new("set_keys_grid")
            .num_columns(2)
            .striped(true)
            .spacing([4.5 * fm.x, fm.x])
            .show(ui, |ui| {
                for (k, desc) in [
                    ("1 / 2 / 3", "Select Face / Named Patch / Solid Body"),
                    ("A", "Select By Angle"),
                    ("U", "Select Unassigned"),
                    ("Tab", "Depth-Peel behind cursor"),
                    ("+ / -", "Grow / Shrink selection"),
                    ("N", "Quick Named Patch Popup"),
                    ("F", "Fit All geometry to viewport"),
                    ("F2", "Expand / Collapse TUI & WSL2 Command History"),
                    ("F4", "Toggle Floating OpenFOAM Case Browser (right)"),
                    ("F5", "Refresh OpenFOAM Case Browser tree"),
                    ("F7", "Toggle SolidCraft Adaptive Ground Grid (z = 0)"),
                    ("F8", "Toggle 3D Shaded Coordinate Origin Triad (0,0,0)"),
                    ("F9", "Toggle 3D Floating Boundary Condition Badges"),
                    ("Esc", "Close active modal / clear selection"),
                    ("LMB / Drag", "GPU Face Picking & Window/Crossing Box Select"),
                    ("RMB", "Open 3D Viewport / Case Browser Context Menu"),
                ] {
                    uiKit::row(ui, UiDensity::Inline, |ui, m| {
                        uiKit::monoChip(ui, tokens, m, k);
                    });
                    uiKit::row(ui, UiDensity::Inline, |ui, m| {
                        uiKit::rowLabel(
                            ui,
                            tokens,
                            m,
                            desc,
                            tokens.textPrimary,
                            false,
                            false,
                            false,
                        );
                    });
                    ui.end_row();
                }
            });
    });
}

fn showTabSession(
    ui: &mut Ui,
    tokens: Tokens,
    s: &mut AppSettings,
    etagHex: &str,
    activeCaseDir: Option<&str>,
    activeCacheDir: &str,
) -> SettingsEvents {
    let mut events = SettingsEvents::default();
    uiKit::sectionHeader(
        ui,
        tokens,
        SvgIcon::HardDrive,
        "Self-Contained Case & Binary Cache (FFPR v1)",
    );
    uiKit::card(ui, tokens, |ui| {
        uiKit::formGrid(ui, "set_sess_grid", |ui| {
            uiKit::formRowCheckbox(
                ui,
                tokens,
                "Auto-save Case",
                &mut s.autoSaveSession,
                "Write freeFOAM/project.ffproj automatically",
            );

            let caseLbl =
                activeCaseDir.unwrap_or("Untitled (not bound to a Case folder yet)");
            uiKit::formRowReadonly(ui, tokens, "Active Case Dir", caseLbl, None, true);
            uiKit::formRowReadonly(
                ui,
                tokens,
                "Active Cache Dir",
                activeCacheDir,
                Some(tokens.textMuted),
                true,
            );

            uiKit::formRow(ui, tokens, "Scratch Cache", "", |ui, m| {
                uiKit::textInput(ui, tokens, m, &mut s.cacheDir, ui.available_width(), "");
            });

            uiKit::formRowReadonly(
                ui,
                tokens,
                "Active CADM ETag",
                &format!("xxh3:{etagHex}"),
                Some(tokens.accent),
                true,
            );

            let (files, bytes) = cacheDirStats(activeCacheDir);
            uiKit::formRow(ui, tokens, "Cache Footprint", "", |ui, m| {
                uiKit::chip(
                    ui,
                    tokens,
                    m,
                    &format!("{files} files · {:.2} MB", bytes as f64 / (1024.0 * 1024.0)),
                    uiKit::ChipTone::Muted,
                );
                if uiKit::pillBtn(
                    ui,
                    tokens,
                    m,
                    "Clear Cache",
                    Some(SvgIcon::Trash),
                    Some(tokens.warn),
                    "Delete cached brep/smb/cadm files",
                )
                .clicked()
                {
                    events.clearCache = true;
                }
            });

            uiKit::formRow(ui, tokens, "Physics Schemas", "", |ui, m| {
                if uiKit::pillBtn(
                    ui,
                    tokens,
                    m,
                    "Export Default Schemas...",
                    Some(SvgIcon::Download),
                    None,
                    &PhysicsSchemaRegistry::userSchemaDir().display().to_string(),
                )
                .clicked()
                {
                    events.exportSchemas = true;
                }
            });
        });
    });
    events
}

fn cacheDirStats(dir: &str) -> (usize, u64) {
    let mut count = 0usize;
    let mut bytes = 0u64;
    for sub in ["brep", "smb", "cadm"] {
        if let Ok(entries) = std::fs::read_dir(std::path::Path::new(dir).join(sub)) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata()
                    && meta.is_file()
                {
                    count += 1;
                    bytes += meta.len();
                }
            }
        }
    }
    (count, bytes)
}
