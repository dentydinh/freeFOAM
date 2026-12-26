#![allow(non_snake_case)]


extern crate freeFOAMUiKit;

pub mod camera;

pub fn quantizePos(p: [f32; 3]) -> [i64; 3] {
    let q = (glam::DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64) * 1e4).round();
    [q.x as i64, q.y as i64, q.z as i64]
}

pub mod viewportRenderer;

use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
    ShadedWithEdges,
    Shaded,
    Wireframe,
    ScalarField,
}

impl DisplayMode {
    pub const ALL: [Self; 4] = [
        Self::ShadedWithEdges,
        Self::Shaded,
        Self::Wireframe,
        Self::ScalarField,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ShadedWithEdges => "Shaded + Edges",
            Self::Shaded => "Shaded",
            Self::Wireframe => "Wireframe",
            Self::ScalarField => "Field / Quality",
        }
    }

    pub fn asU32(self) -> u32 {
        match self {
            Self::ShadedWithEdges => 0,
            Self::Shaded => 1,
            Self::Wireframe => 2,
            Self::ScalarField => 3,
        }
    }

    pub fn fromU32(v: u32) -> Self {
        match v {
            1 => Self::Shaded,
            2 => Self::Wireframe,
            3 => Self::ScalarField,
            _ => Self::ShadedWithEdges,
        }
    }
}

pub fn safeDx12Compiler() -> wgpu::Dx12Compiler {
    static CHOSEN: OnceLock<wgpu::Dx12Compiler> = OnceLock::new();
    CHOSEN
        .get_or_init(|| {
            if let Ok(val) = std::env::var("WGPU_DX12_COMPILER") {
                if val.eq_ignore_ascii_case("dxc") {
                    return wgpu::Dx12Compiler::DynamicDxc {
                        dxc_path: "dxcompiler.dll".into(),
                    };
                }
                if val.eq_ignore_ascii_case("fxc") {
                    return wgpu::Dx12Compiler::Fxc;
                }
            }
            if let Some(localDxc) = dxcBesideExe() {
                wgpu::Dx12Compiler::DynamicDxc {
                    dxc_path: localDxc.to_string_lossy().into_owned(),
                }
            } else {
                wgpu::Dx12Compiler::Fxc
            }
        })
        .clone()
}

fn dxcBesideExe() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let dxc = dir.join("dxcompiler.dll");
    let dxil = dir.join("dxil.dll");
    (dxc.is_file() && dxil.is_file()).then_some(dxc)
}
