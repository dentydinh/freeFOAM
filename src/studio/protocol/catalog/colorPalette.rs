use crate::assetsCatalogGenerated::ff::assets as fb;
use std::path::{Path, PathBuf};

const EMBEDDED_PALETTES_FFB: &[u8] = include_bytes!("../../../../assets/palettes/colorPalettes.ffb");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorSwatch {
    pub id: String,
    pub name: String,
    pub hex: String,
    pub rgba: [u8; 4],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorPalette {
    pub id: String,
    pub label: String,
    pub category: String,
    pub swatches: Vec<ColorSwatch>,
}

#[derive(Debug, Clone)]
pub struct ColorPaletteRegistry {
    palettes: Vec<ColorPalette>,
}

impl Default for ColorPaletteRegistry {
    fn default() -> Self {
        Self::loadDefault()
    }
}

impl ColorPaletteRegistry {
    pub fn loadDefault() -> Self {
        let mut reg = Self {
            palettes: Vec::new(),
        };
        let _ = reg.mergeFfbBytes(EMBEDDED_PALETTES_FFB);
        for dir in Self::candidateAssetDirs() {
            reg.loadDir(&dir);
        }
        reg
    }

    fn candidateAssetDirs() -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Ok(exe) = std::env::current_exe()
            && let Some(parent) = exe.parent()
        {
            dirs.push(parent.join("assets").join("palettes"));
            if let Some(grand) = parent.parent() {
                dirs.push(grand.join("assets").join("palettes"));
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            dirs.push(cwd.join("assets").join("palettes"));
        }
        dirs
    }

    pub fn loadDir(&mut self, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|s| s.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("ffb"))
            })
            .collect();
        paths.sort();
        for path in paths {
            if let Ok(raw) = std::fs::read(&path) {
                let _ = self.mergeFfbBytes(&raw);
            }
        }
    }

    pub fn mergeFfbBytes(&mut self, bytes: &[u8]) -> Result<usize, String> {
        let root = flatbuffers::root::<fb::AssetsCatalogRoot>(bytes)
            .map_err(|e| format!("invalid color palette ffb: {e}"))?;
        let Some(bundle) = root.colorPalettes() else {
            return Ok(0);
        };
        let Some(palList) = bundle.palettes() else {
            return Ok(0);
        };
        let mut loaded = 0usize;
        for rp in palList.iter() {
            let swatches: Vec<ColorSwatch> = rp
                .swatches()
                .map(|swList| {
                    swList
                        .iter()
                        .filter_map(|rs| {
                            let rgba = Self::parseHex(rs.hex().unwrap_or_default())?;
                            Some(ColorSwatch {
                                id: rs.id().unwrap_or_default().to_string(),
                                name: rs.name().unwrap_or_default().to_string(),
                                hex: Self::formatHex(rgba),
                                rgba,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            if swatches.is_empty() {
                continue;
            }
            let pal = ColorPalette {
                id: rp.id().unwrap_or_default().to_string(),
                label: rp.label().unwrap_or_default().to_string(),
                category: rp.category().unwrap_or_default().to_string(),
                swatches,
            };
            if let Some(existing) = self.palettes.iter_mut().find(|p| p.id == pal.id) {
                *existing = pal;
            } else {
                self.palettes.push(pal);
            }
            loaded += 1;
        }
        Ok(loaded)
    }

    pub fn palettes(&self) -> &[ColorPalette] {
        &self.palettes
    }

    pub fn palette(&self, id: &str) -> Option<&ColorPalette> {
        self.palettes.iter().find(|p| p.id == id)
    }

    pub fn defaultPalette(&self) -> Option<&ColorPalette> {
        self.palette("cfdBoundary").or_else(|| self.palettes.first())
    }

    fn parseHex(raw: &str) -> Option<[u8; 4]> {
        let s = raw.trim().trim_start_matches('#');
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some([r, g, b, 255])
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some([r, g, b, a])
            }
            _ => None,
        }
    }

    pub fn formatHex(rgba: [u8; 4]) -> String {
        format!("#{:02X}{:02X}{:02X}", rgba[0], rgba[1], rgba[2])
    }
}

pub const DEFAULT_WALL_RGBA: [u8; 4] = [136, 146, 158, 255];

fn hslToRgb(hDeg: f32, s: f32, l: f32) -> [u8; 4] {
    let h = (hDeg % 360.0 + 360.0) % 360.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    [
        ((r1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((g1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((b1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        255,
    ]
}

pub fn distinctColor256(index: u8) -> [u8; 4] {
    if index == 0 {
        return DEFAULT_WALL_RGBA;
    }
    let idx = (index - 1) as usize;
    let tiers: [(f32, f32); 4] = [
        (0.74, 0.56),
        (0.68, 0.68),
        (0.82, 0.44),
        (0.56, 0.74),
    ];
    let (s, l) = tiers[idx % tiers.len()];
    let hue = ((idx as f32) * 137.50776) % 360.0;
    hslToRgb(hue, s, l)
}

pub fn allocateUniquePatchColor(used: &[[u8; 4]], isDefaultWall: bool) -> [u8; 4] {
    if isDefaultWall {
        return DEFAULT_WALL_RGBA;
    }
    for idx in 1u8..=255u8 {
        let cand = distinctColor256(idx);
        if !used.iter().any(|u| u[0] == cand[0] && u[1] == cand[1] && u[2] == cand[2]) {
            return cand;
        }
    }
    distinctColor256((used.len() % 255 + 1) as u8)
}

pub fn deduplicatePatchColors(entries: &mut [(bool, [u8; 4])]) {
    let mut used: Vec<[u8; 4]> = Vec::with_capacity(entries.len());
    for (isDefaultWall, col) in entries.iter_mut() {
        if *isDefaultWall {
            *col = DEFAULT_WALL_RGBA;
            continue;
        }
        let isDup = used.iter().any(|u| u[0] == col[0] && u[1] == col[1] && u[2] == col[2]);
        let isNeutralGrey = col[0] == DEFAULT_WALL_RGBA[0]
            && col[1] == DEFAULT_WALL_RGBA[1]
            && col[2] == DEFAULT_WALL_RGBA[2];
        if isDup || isNeutralGrey || (col[0] == 0 && col[1] == 0 && col[2] == 0) {
            *col = allocateUniquePatchColor(&used, false);
        }
        used.push(*col);
    }
}
