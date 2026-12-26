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

const BRAND_LOGO_PNG: &[u8] = include_bytes!("../../../assets/brand/freeFOAMLogo256.png");

fn loadWindowIcon() -> Option<Arc<egui::IconData>> {
    let decoder = png::Decoder::new(std::io::Cursor::new(BRAND_LOGO_PNG));
    let mut reader = decoder.read_info().ok()?;
    let bufSize = reader.output_buffer_size()?;
    let mut buf = vec![0u8; bufSize];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in raw.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        _ => return None,
    };
    Some(Arc::new(egui::IconData {
        rgba,
        width: info.width,
        height: info.height,
    }))
}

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

    let isAudit = std::env::var_os("FREEFOAM_UI_AUDIT_DIR").is_some();
    let mut viewportBuilder = egui::ViewportBuilder::default()
        .with_title("freeFOAM Studio")
        .with_decorations(false);
    viewportBuilder = if isAudit {
        viewportBuilder
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0])
    } else {
        viewportBuilder
            .with_inner_size([580.0, 340.0])
            .with_min_inner_size([580.0, 340.0])
            .with_max_inner_size([580.0, 340.0])
            .with_maximized(false)
            .with_resizable(false)
    };
    if let Some(iconData) = loadWindowIcon() {
        viewportBuilder = viewportBuilder.with_icon(iconData);
    }

    let options = eframe::NativeOptions {
        viewport: viewportBuilder,
        centered: true,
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
