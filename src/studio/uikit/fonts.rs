use egui::epaint::text::{HintingTarget, SmoothHinting};
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, RichText};
use std::sync::Arc;

pub const FAMILY_SEMIBOLD: &str = "SemiBold";
pub const FAMILY_BOLD: &str = "Bold";

fn applyCrispHinting(data: &mut FontData) {
    data.tweak.hinting = Some(true);
    data.tweak.subpixel_binning = Some(false);
    data.tweak.hinting_target = HintingTarget::Smooth(SmoothHinting {
        light: false,
        symmetric_rendering: false,
        preserve_linear_metrics: false,
    });
}

fn staticFont(bytes: &'static [u8]) -> Arc<FontData> {
    let mut data = FontData::from_static(bytes);
    applyCrispHinting(&mut data);
    Arc::new(data)
}

pub fn install(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();

    defs.font_data.insert(
        "ssp_regular".into(),
        staticFont(include_bytes!("../../../assets/fonts/SourceSansPro-Regular.ttf")),
    );
    defs.font_data.insert(
        "ssp_semibold".into(),
        staticFont(include_bytes!("../../../assets/fonts/SourceSansPro-Semibold.ttf")),
    );
    defs.font_data.insert(
        "ssp_bold".into(),
        staticFont(include_bytes!("../../../assets/fonts/SourceSansPro-Bold.ttf")),
    );
    defs.font_data.insert(
        "jb_mono".into(),
        staticFont(include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf")),
    );

    let mut uiRegPrimary = "ssp_regular".to_string();
    let mut uiSbPrimary = "ssp_semibold".to_string();
    let mut uiBoldPrimary = "ssp_bold".to_string();
    let monoPrimary = "jb_mono".to_string();

    #[cfg(windows)]
    {
        let loadSys = |defs: &mut FontDefinitions, key: &str, fileName: &str| -> bool {
            let p = std::path::Path::new(r"C:\Windows\Fonts").join(fileName);
            if let Ok(bytes) = std::fs::read(p) {
                let mut data = FontData::from_owned(bytes);
                applyCrispHinting(&mut data);
                defs.font_data.insert(key.into(), Arc::new(data));
                true
            } else {
                false
            }
        };
        if loadSys(&mut defs, "sys_ui_reg", "segoeui.ttf") {
            uiRegPrimary = "sys_ui_reg".into();
        }
        if loadSys(&mut defs, "sys_ui_sb", "seguisb.ttf") {
            uiSbPrimary = "sys_ui_sb".into();
        } else if defs.font_data.contains_key("sys_ui_reg") {
            uiSbPrimary = "sys_ui_reg".into();
        }
        if loadSys(&mut defs, "sys_ui_bold", "segoeuib.ttf") {
            uiBoldPrimary = "sys_ui_bold".into();
        }
    }

    {
        let fam = defs.families.entry(FontFamily::Proportional).or_default();
        if uiRegPrimary != "ssp_regular" {
            fam.insert(0, "ssp_regular".into());
        }
        fam.insert(0, uiRegPrimary.clone());
    }

    {
        let fam = defs.families.entry(FontFamily::Monospace).or_default();
        if monoPrimary != "jb_mono" {
            fam.insert(0, "jb_mono".into());
        }
        fam.insert(0, monoPrimary);
    }

    defs.families.insert(
        FontFamily::Name(Arc::from(FAMILY_SEMIBOLD)),
        vec![uiSbPrimary, uiRegPrimary.clone(), "ssp_semibold".into(), "ssp_regular".into()],
    );
    defs.families.insert(
        FontFamily::Name(Arc::from(FAMILY_BOLD)),
        vec![uiBoldPrimary, uiRegPrimary, "ssp_bold".into(), "ssp_regular".into()],
    );

    ctx.set_fonts(defs);
}

pub fn semiboldId(size: f32) -> FontId {
    FontId::new(size.round().max(9.0), FontFamily::Name(Arc::from(FAMILY_SEMIBOLD)))
}

pub fn boldId(size: f32) -> FontId {
    FontId::new(size.round().max(9.0), FontFamily::Name(Arc::from(FAMILY_BOLD)))
}

pub fn semibold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(semiboldId(size)).color(color)
}

pub fn bold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(boldId(size)).color(color)
}
