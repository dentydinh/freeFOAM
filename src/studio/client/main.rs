#![allow(non_snake_case)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cadToolState;
pub use freeFOAMGpu as gpu;
mod net;
mod selection;
mod ui;

use app::FreeFoamApp;
use egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use std::sync::Arc;
use ui::settings::{GraphicsPowerPref, GraphicsSettings};

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter("info,wgpu_core=warn,wgpu_hal=warn")
        .init();

    let gfxBoot = GraphicsSettings::loadFromDisk();

    let mut wgpuSetup = WgpuSetupCreateNew::without_display_handle();
    wgpuSetup.instance_descriptor.backends = gfxBoot.backendPref.toWgpuBackends();
    wgpuSetup.power_preference = gfxBoot.powerPref.toWgpuPower();
    wgpuSetup.instance_descriptor.backend_options.dx12.shader_compiler =
        gpu::safeDx12Compiler();

    if gfxBoot.powerPref == GraphicsPowerPref::SoftwareCpu {
        wgpuSetup.native_adapter_selector = Some(Arc::new(|adapters, surface| {
            let compatible = |a: &wgpu::Adapter| {
                surface.is_none_or(|s| a.is_surface_supported(s))
            };
            adapters
                .iter()
                .find(|a| a.get_info().device_type == wgpu::DeviceType::Cpu && compatible(a))
                .or_else(|| adapters.iter().find(|a| compatible(a)))
                .cloned()
                .ok_or_else(|| "No compatible wgpu adapter found".to_string())
        }));
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("freeFOAM Studio")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0])
            .with_decorations(false),
        depth_buffer: 0,
        stencil_buffer: 0,
        multisampling: 1,
        wgpu_options: WgpuConfiguration {
            surface: egui_wgpu::SurfaceConfig {
                present_mode: gfxBoot.presentMode.toWgpuPresentMode(),
                desired_maximum_frame_latency: Some(gfxBoot.maxFrameLatency as u32),
            },
            wgpu_setup: WgpuSetup::CreateNew(wgpuSetup),
            ..Default::default()
        },
        ..Default::default()
    };

    eframe::run_native(
        "freeFOAM Studio",
        options,
        Box::new(|cc| Ok(Box::new(FreeFoamApp::new(cc)))),
    )
}
