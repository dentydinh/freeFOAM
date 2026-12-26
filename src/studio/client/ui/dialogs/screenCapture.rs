use crate::gpu::viewportRenderer::CaptureBackgroundMode;
use crate::ui::dialogs::{DialogOutcome, DialogShell, DialogShellConfig};
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::Tokens;
use crate::ui::uiKit::{self, UiDensity, UiMetrics};
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaptureOutputMode {
    CurrentViewPng,
    #[default]
    CopyToClipboard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaptureOrientation {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone)]
pub struct PendingCaptureDelivery {
    pub label: String,
    pub comment: String,
    pub insertDateTime: bool,
    pub stampCaption: bool,
    pub mode: CaptureOutputMode,
    pub background: CaptureBackgroundMode,
    pub darkBanner: bool,
    pub savePath: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct ScreenCaptureState {
    pub open: bool,
    pub label: String,
    pub comment: String,
    pub insertDateTime: bool,
    pub stampCaption: bool,
    pub mode: CaptureOutputMode,
    pub wholeModel: bool,
    pub resolutionFrac: f32,
    pub orientation: CaptureOrientation,
    pub background: CaptureBackgroundMode,
    pub includeGridAndAxes: bool,
    pub viewportSizePx: [u32; 2],
    pub pendingDelivery: Option<PendingCaptureDelivery>,
}

impl Default for ScreenCaptureState {
    fn default() -> Self {
        Self {
            open: false,
            label: String::new(),
            comment: String::new(),
            insertDateTime: false,
            stampCaption: false,
            mode: CaptureOutputMode::CopyToClipboard,
            wholeModel: false,
            resolutionFrac: 1.0,
            orientation: CaptureOrientation::Horizontal,
            background: CaptureBackgroundMode::Viewport,
            includeGridAndAxes: true,
            viewportSizePx: [1920, 1080],
            pendingDelivery: None,
        }
    }
}

impl ScreenCaptureState {
    pub fn targetResolution(&self) -> [u32; 2] {
        let mut bw = self.viewportSizePx[0].max(320);
        let mut bh = self.viewportSizePx[1].max(240);
        match self.orientation {
            CaptureOrientation::Horizontal => {
                if bh > bw {
                    std::mem::swap(&mut bw, &mut bh);
                }
            }
            CaptureOrientation::Vertical => {
                if bw > bh {
                    std::mem::swap(&mut bw, &mut bh);
                }
            }
        }
        let maxSide = bw.max(bh) as f32;
        let maxScale = (4096.0 / maxSide).clamp(1.0, 4.0);
        let scale = 1.0 + self.resolutionFrac.clamp(0.0, 1.0) * (maxScale - 1.0);
        let rw = (((bw as f32 * scale).round() as u32) & !1).clamp(64, 4096);
        let rh = (((bh as f32 * scale).round() as u32) & !1).clamp(64, 4096);
        [rw, rh]
    }
}

#[derive(Default)]
pub struct ScreenCaptureEvents {
    pub confirmCapture: bool,
}

pub fn showScreenCaptureDialog(
    ctx: &egui::Context,
    tokens: Tokens,
    state: &mut ScreenCaptureState,
) -> ScreenCaptureEvents {
    let mut ev = ScreenCaptureEvents::default();
    if !state.open {
        return ev;
    }

    let screen = ctx.content_rect();
    let mut cfg = DialogShellConfig::modal(
        "ff_screen_capture_dialog",
        "Screen Capture",
        SvgIcon::Camera,
    );
    cfg.subtitle = Some("High-Resolution 3D Viewport Snapshot (Ctrl+Q)");
    cfg.width = (screen.width() * 0.34).clamp(400.0, 480.0);
    cfg.maxBodyHeight = (screen.height() * 0.78).clamp(420.0, 680.0);
    cfg.primaryLabel = match state.mode {
        CaptureOutputMode::CurrentViewPng => "Save PNG",
        CaptureOutputMode::CopyToClipboard => "Copy",
    };
    cfg.showCancel = true;

    let [targetW, targetH] = state.targetResolution();
    let resBadge = format!("{targetW}x{targetH}");

    let outcome = DialogShell::show(ctx, tokens, &cfg, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Form);

        uiKit::card(ui, tokens, |ui| {
            uiKit::sectionHeader(ui, tokens, SvgIcon::Tag, "Caption & Metadata");
            uiKit::row(ui, UiDensity::Form, |ui, rm| {
                uiKit::rowLabel(ui, tokens, rm, "Label", tokens.textMuted, false, false, false);
            });
            uiKit::textInput(
                ui,
                tokens,
                m,
                &mut state.label,
                ui.available_width(),
                "View - Case Name",
            );
            ui.add_space(m.gapY);
            uiKit::row(ui, UiDensity::Form, |ui, rm| {
                uiKit::rowLabel(ui, tokens, rm, "Comment", tokens.textMuted, false, false, false);
            });
            uiKit::textInput(
                ui,
                tokens,
                m,
                &mut state.comment,
                ui.available_width(),
                "Optional note stamped on capture",
            );
            ui.add_space(m.gapY);
            uiKit::checkboxRow(ui, tokens, m, "Insert date and time", &mut state.insertDateTime);
            uiKit::checkboxRow(ui, tokens, m, "Stamp caption bar on image", &mut state.stampCaption);
        });

        ui.add_space(m.gapY);

        uiKit::card(ui, tokens, |ui| {
            uiKit::sectionHeader(ui, tokens, SvgIcon::Camera, "Screen Capture Type");
            if uiKit::radioCard(
                ui,
                tokens,
                state.mode == CaptureOutputMode::CurrentViewPng,
                SvgIcon::Save,
                "Current view (PNG)",
                "Export clean offscreen 3D render to PNG file",
            ) {
                state.mode = CaptureOutputMode::CurrentViewPng;
            }
            ui.add_space(m.gapY * 0.75);
            if uiKit::radioCard(
                ui,
                tokens,
                state.mode == CaptureOutputMode::CopyToClipboard,
                SvgIcon::ExternalLink,
                "Copy to clipboard",
                "Copy image directly to clipboard for instant Ctrl+V",
            ) {
                state.mode = CaptureOutputMode::CopyToClipboard;
            }

            ui.add_space(m.gapY);
            uiKit::checkboxRow(ui, tokens, m, "Whole model (Fit all before capture)", &mut state.wholeModel);

            ui.add_space(m.gapY);
            uiKit::splitRow(
                ui,
                UiDensity::Form,
                |ui, rm| {
                    uiKit::rowLabel(ui, tokens, rm, "Resolution", tokens.textPrimary, true, false, false);
                },
                |ui, rm| {
                    uiKit::monoChip(ui, tokens, rm, &resBadge);
                },
            );
            let sliderW = ui.available_width().max(120.0);
            uiKit::slider(ui, tokens, m, &mut state.resolutionFrac, 0.0..=1.0, sliderW, tokens.accent);
            uiKit::splitRow(
                ui,
                UiDensity::Inline,
                |ui, rm| {
                    uiKit::rowLabel(ui, tokens, rm, "standard", tokens.textMuted, false, false, false);
                },
                |ui, rm| {
                    uiKit::rowLabel(ui, tokens, rm, "high", tokens.textMuted, false, false, false);
                },
            );
        });

        ui.add_space(m.gapY);

        uiKit::card(ui, tokens, |ui| {
            uiKit::sectionHeader(ui, tokens, SvgIcon::Layers, "Layout & Background");
            uiKit::formGrid(ui, "ff_screen_capture_layout_grid", |ui| {
                uiKit::formRow(ui, tokens, "Orientation", "Landscape or Portrait aspect ratio", |ui, rm| {
                    uiKit::segmentedTabs(
                        ui,
                        tokens,
                        rm,
                        &[
                            (CaptureOrientation::Horizontal, "Horizontal"),
                            (CaptureOrientation::Vertical, "Vertical"),
                        ],
                        &mut state.orientation,
                        false,
                    );
                });
                uiKit::formRow(ui, tokens, "Background", "Viewport theme, clean white, or alpha", |ui, rm| {
                    uiKit::segmentedTabs(
                        ui,
                        tokens,
                        rm,
                        &[
                            (CaptureBackgroundMode::Viewport, "Viewport"),
                            (CaptureBackgroundMode::White, "White"),
                            (CaptureBackgroundMode::Transparent, "Alpha"),
                        ],
                        &mut state.background,
                        false,
                    );
                });
            });
            ui.add_space(m.gapY * 0.5);
            uiKit::checkboxRow(
                ui,
                tokens,
                m,
                "Include grid & origin triad",
                &mut state.includeGridAndAxes,
            );
        });
    });

    match outcome {
        DialogOutcome::Apply => {
            ev.confirmCapture = true;
        }
        DialogOutcome::Cancel | DialogOutcome::Closed => {
            state.open = false;
        }
        DialogOutcome::None | DialogOutcome::Extra | DialogOutcome::TogglePopout | DialogOutcome::FooterAction(_) => {}
    }
    ev
}

pub fn sanitizeCaptureFileName(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches([' ', '.']);
    if trimmed.is_empty() {
        "freeFOAM_capture".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn finalizeCaptureDelivery(
    delivery: &PendingCaptureDelivery,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
) -> Result<String, String> {
    let mut lines: Vec<String> = Vec::new();
    let shouldStamp = delivery.stampCaption || delivery.insertDateTime || !delivery.comment.trim().is_empty();
    if shouldStamp {
        let lbl = delivery.label.trim();
        let ts = if delivery.insertDateTime {
            Some(localTimestampString())
        } else {
            None
        };
        match (lbl.is_empty(), ts) {
            (false, Some(t)) => lines.push(format!("{lbl}   |   {t}")),
            (false, None) => lines.push(lbl.to_string()),
            (true, Some(t)) => lines.push(t),
            (true, None) => {}
        }
        let cmt = delivery.comment.trim();
        if !cmt.is_empty() {
            lines.push(cmt.to_string());
        }
    }

    let (finalW, finalH, finalRgba) = if lines.is_empty() {
        (width, height, rgba)
    } else {
        stampCaptionBanner(width, height, rgba, &lines, delivery.darkBanner)
    };

    match delivery.mode {
        CaptureOutputMode::CurrentViewPng => {
            let path = delivery
                .savePath
                .as_deref()
                .ok_or_else(|| "Missing PNG destination path.".to_string())?;
            writeRgbaPng(path, finalW, finalH, &finalRgba)?;
            Ok(format!(
                "Saved screenshot ({finalW}x{finalH}) to '{}'.",
                path.display()
            ))
        }
        CaptureOutputMode::CopyToClipboard => {
            let compositeWhite = delivery.background == CaptureBackgroundMode::Transparent;
            copyRgbaToClipboard(finalW, finalH, &finalRgba, compositeWhite)?;
            Ok(format!("Copied screenshot ({finalW}x{finalH}) to clipboard."))
        }
    }
}

fn writeRgbaPng(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file = File::create(path).map_err(|e| e.to_string())?;
    let w = BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())
}

#[cfg(windows)]
mod winNative {
    use std::ffi::c_void;

    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        dayOfWeek: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        biSize: u32,
        biWidth: i32,
        biHeight: i32,
        biPlanes: u16,
        biBitCount: u16,
        biCompression: u32,
        biSizeImage: u32,
        biXPelsPerMeter: i32,
        biYPelsPerMeter: i32,
        biClrUsed: u32,
        biClrImportant: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        bmiHeader: BitmapInfoHeader,
        bmiColors: [u32; 1],
    }

    #[repr(C)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        #[link_name = "GetLocalTime"]
        fn getLocalTime(st: *mut SystemTime);
        #[link_name = "GlobalAlloc"]
        fn globalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        #[link_name = "GlobalLock"]
        fn globalLock(mem: *mut c_void) -> *mut c_void;
        #[link_name = "GlobalUnlock"]
        fn globalUnlock(mem: *mut c_void) -> i32;
        #[link_name = "GlobalFree"]
        fn globalFree(mem: *mut c_void) -> *mut c_void;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        #[link_name = "OpenClipboard"]
        fn openClipboard(hwnd: *mut c_void) -> i32;
        #[link_name = "EmptyClipboard"]
        fn emptyClipboard() -> i32;
        #[link_name = "SetClipboardData"]
        fn setClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
        #[link_name = "GetClipboardData"]
        fn getClipboardData(format: u32) -> *mut c_void;
        #[link_name = "IsClipboardFormatAvailable"]
        fn isClipboardFormatAvailable(format: u32) -> i32;
        #[link_name = "GetClipboardSequenceNumber"]
        fn getClipboardSequenceNumber() -> u32;
        #[link_name = "CloseClipboard"]
        fn closeClipboard() -> i32;
        #[link_name = "DrawTextW"]
        fn drawTextW(hdc: *mut c_void, text: *const u16, count: i32, rect: *mut WinRect, flags: u32) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        #[link_name = "CreateCompatibleDC"]
        fn createCompatibleDc(hdc: *mut c_void) -> *mut c_void;
        #[link_name = "DeleteDC"]
        fn deleteDc(hdc: *mut c_void) -> i32;
        #[link_name = "CreateDIBSection"]
        fn createDibSection(
            hdc: *mut c_void,
            bmi: *const BitmapInfo,
            usage: u32,
            bits: *mut *mut c_void,
            section: *mut c_void,
            offset: u32,
        ) -> *mut c_void;
        #[link_name = "SelectObject"]
        fn selectObject(hdc: *mut c_void, obj: *mut c_void) -> *mut c_void;
        #[link_name = "DeleteObject"]
        fn deleteObject(obj: *mut c_void) -> i32;
        #[link_name = "CreateFontW"]
        fn createFontW(
            height: i32,
            width: i32,
            escapement: i32,
            orientation: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strikeOut: u32,
            charSet: u32,
            outPrecision: u32,
            clipPrecision: u32,
            quality: u32,
            pitchAndFamily: u32,
            faceName: *const u16,
        ) -> *mut c_void;
        #[link_name = "SetBkMode"]
        fn setBkMode(hdc: *mut c_void, mode: i32) -> i32;
        #[link_name = "SetTextColor"]
        fn setTextColor(hdc: *mut c_void, color: u32) -> u32;
        #[link_name = "GdiFlush"]
        fn gdiFlush() -> i32;
    }

    pub fn localTimestamp() -> String {
        let mut st = SystemTime {
            year: 0,
            month: 0,
            dayOfWeek: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        unsafe { getLocalTime(&mut st) };
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            st.year, st.month, st.day, st.hour, st.minute, st.second
        )
    }

    pub fn copyDib(width: u32, height: u32, rgba: &[u8], compositeWhite: bool) -> Result<(), String> {
        let pixelBytes = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "Image size overflow.".to_string())?;
        if rgba.len() < pixelBytes {
            return Err("Invalid RGBA buffer size.".to_string());
        }

        let headerSize = std::mem::size_of::<BitmapInfoHeader>();
        let totalSize = headerSize + pixelBytes;
        const GMEM_MOVEABLE: u32 = 0x0002;
        const CF_DIB: u32 = 8;

        let hMem = unsafe { globalAlloc(GMEM_MOVEABLE, totalSize) };
        if hMem.is_null() {
            return Err("GlobalAlloc failed for clipboard DIB.".to_string());
        }

        let ptr = unsafe { globalLock(hMem) } as *mut u8;
        if ptr.is_null() {
            unsafe { globalFree(hMem) };
            return Err("GlobalLock failed for clipboard DIB.".to_string());
        }

        let hdr = BitmapInfoHeader {
            biSize: headerSize as u32,
            biWidth: width as i32,
            biHeight: height as i32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0,
            biSizeImage: pixelBytes as u32,
            biXPelsPerMeter: 3780,
            biYPelsPerMeter: 3780,
            biClrUsed: 0,
            biClrImportant: 0,
        };

        unsafe {
            std::ptr::copy_nonoverlapping(&hdr as *const BitmapInfoHeader as *const u8, ptr, headerSize);
            let dst = std::slice::from_raw_parts_mut(ptr.add(headerSize), pixelBytes);
            let w = width as usize;
            let h = height as usize;
            for y in 0..h {
                let srcRow = (h - 1 - y) * w * 4;
                let dstRow = y * w * 4;
                for x in 0..w {
                    let s = srcRow + x * 4;
                    let d = dstRow + x * 4;
                    let (r, g, b, a) = (rgba[s], rgba[s + 1], rgba[s + 2], rgba[s + 3]);
                    if compositeWhite && a < 255 {
                        let af = a as u32;
                        let inv = 255 - af;
                        dst[d] = ((b as u32 * af + 255 * inv) / 255) as u8;
                        dst[d + 1] = ((g as u32 * af + 255 * inv) / 255) as u8;
                        dst[d + 2] = ((r as u32 * af + 255 * inv) / 255) as u8;
                        dst[d + 3] = 255;
                    } else {
                        dst[d] = b;
                        dst[d + 1] = g;
                        dst[d + 2] = r;
                        dst[d + 3] = 255;
                    }
                }
            }
            globalUnlock(hMem);
        }

        if unsafe { openClipboard(std::ptr::null_mut()) } == 0 {
            unsafe { globalFree(hMem) };
            return Err("OpenClipboard failed.".to_string());
        }
        unsafe { emptyClipboard() };
        let res = unsafe { setClipboardData(CF_DIB, hMem) };
        unsafe { closeClipboard() };
        if res.is_null() {
            unsafe { globalFree(hMem) };
            return Err("SetClipboardData(CF_DIB) failed.".to_string());
        }
        Ok(())
    }

    pub fn copyUnicodeText(text: &str) -> Result<(), String> {
        const GMEM_MOVEABLE: u32 = 0x0002;
        const CF_UNICODETEXT: u32 = 13;
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let bytes = wide.len() * std::mem::size_of::<u16>();
        let hMem = unsafe { globalAlloc(GMEM_MOVEABLE, bytes) };
        if hMem.is_null() {
            return Err("GlobalAlloc failed for clipboard text.".to_string());
        }
        let ptr = unsafe { globalLock(hMem) } as *mut u16;
        if ptr.is_null() {
            unsafe { globalFree(hMem) };
            return Err("GlobalLock failed for clipboard text.".to_string());
        }
        unsafe {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            globalUnlock(hMem);
        }
        let mut opened = false;
        for _ in 0..5 {
            if unsafe { openClipboard(std::ptr::null_mut()) } != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        if !opened {
            unsafe { globalFree(hMem) };
            return Err("OpenClipboard failed.".to_string());
        }
        unsafe { emptyClipboard() };
        let res = unsafe { setClipboardData(CF_UNICODETEXT, hMem) };
        unsafe { closeClipboard() };
        if res.is_null() {
            unsafe { globalFree(hMem) };
            return Err("SetClipboardData(CF_UNICODETEXT) failed.".to_string());
        }
        Ok(())
    }

    pub fn clipboardSeq() -> u32 {
        unsafe { getClipboardSequenceNumber() }
    }

    pub fn pasteUnicodeText() -> Option<String> {
        const CF_UNICODETEXT: u32 = 13;
        if unsafe { isClipboardFormatAvailable(CF_UNICODETEXT) } == 0 {
            return None;
        }
        if unsafe { openClipboard(std::ptr::null_mut()) } == 0 {
            return None;
        }
        let hData = unsafe { getClipboardData(CF_UNICODETEXT) };
        let out = if !hData.is_null() {
            let ptr = unsafe { globalLock(hData) } as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                unsafe {
                    while *ptr.add(len) != 0 && len < 4_000_000 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    let text = String::from_utf16_lossy(slice);
                    globalUnlock(hData);
                    Some(text)
                }
            } else {
                None
            }
        } else {
            None
        };
        unsafe { closeClipboard() };
        out
    }

    pub fn renderBannerRgba(width: u32, lines: &[String], darkBanner: bool) -> Option<(u32, Vec<u8>)> {
        let fontPx = ((width as f32 / 64.0).round() as i32).clamp(16, 40);
        let padX = (fontPx as f32 * 0.9).round() as i32;
        let padY = (fontPx as f32 * 0.55).round() as i32;
        let lineStep = (fontPx as f32 * 1.35).round() as i32;
        let bannerH = (padY * 2 + lineStep * (lines.len() as i32)).max(36) as u32;

        let hdc = unsafe { createCompatibleDc(std::ptr::null_mut()) };
        if hdc.is_null() {
            return None;
        }

        let bmi = BitmapInfo {
            bmiHeader: BitmapInfoHeader {
                biSize: std::mem::size_of::<BitmapInfoHeader>() as u32,
                biWidth: width as i32,
                biHeight: -(bannerH as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [0],
        };

        let mut bits: *mut c_void = std::ptr::null_mut();
        let hBmp = unsafe {
            createDibSection(
                hdc,
                &bmi,
                0,
                &mut bits,
                std::ptr::null_mut(),
                0,
            )
        };
        if hBmp.is_null() || bits.is_null() {
            unsafe { deleteDc(hdc) };
            return None;
        }

        let oldBmp = unsafe { selectObject(hdc, hBmp) };
        let bgRgba: [u8; 4] = if darkBanner { [24, 29, 38, 255] } else { [245, 247, 250, 255] };
        let borderRgba: [u8; 4] = if darkBanner { [54, 65, 82, 255] } else { [210, 216, 224, 255] };
        let pixelCount = (width as usize) * (bannerH as usize);
        unsafe {
            let buf = std::slice::from_raw_parts_mut(bits as *mut u8, pixelCount * 4);
            for y in 0..bannerH as usize {
                let col = if y < 2 { borderRgba } else { bgRgba };
                let row = y * (width as usize) * 4;
                for x in 0..width as usize {
                    let p = row + x * 4;
                    buf[p] = col[2];
                    buf[p + 1] = col[1];
                    buf[p + 2] = col[0];
                    buf[p + 3] = 255;
                }
            }
        }

        let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let fontBold = unsafe {
            createFontW(-fontPx, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr())
        };
        let fontNorm = unsafe {
            createFontW(-(fontPx * 88 / 100), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr())
        };

        let titleColor: u32 = if darkBanner { 0x00F2ECE6 } else { 0x00261E18 };
        let subColor: u32 = if darkBanner { 0x00B8A89A } else { 0x0064584C };
        unsafe { setBkMode(hdc, 1) };

        let oldFont = unsafe { selectObject(hdc, fontBold) };
        for (idx, line) in lines.iter().enumerate() {
            let useFont = if idx == 0 { fontBold } else { fontNorm };
            let useCol = if idx == 0 { titleColor } else { subColor };
            unsafe {
                selectObject(hdc, useFont);
                setTextColor(hdc, useCol);
            }
            let wide: Vec<u16> = line.encode_utf16().collect();
            let mut rc = WinRect {
                left: padX,
                top: padY + (idx as i32) * lineStep,
                right: (width as i32 - padX).max(padX + 16),
                bottom: padY + ((idx as i32) + 1) * lineStep + 4,
            };
            const DT_LEFT: u32 = 0x0000;
            const DT_SINGLELINE: u32 = 0x0020;
            const DT_VCENTER: u32 = 0x0004;
            const DT_END_ELLIPSIS: u32 = 0x8000;
            unsafe {
                drawTextW(
                    hdc,
                    wide.as_ptr(),
                    wide.len() as i32,
                    &mut rc,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
            }
        }
        unsafe { gdiFlush() };

        let mut outRgba = vec![0u8; pixelCount * 4];
        unsafe {
            let buf = std::slice::from_raw_parts(bits as *const u8, pixelCount * 4);
            for i in 0..pixelCount {
                let p = i * 4;
                outRgba[p] = buf[p + 2];
                outRgba[p + 1] = buf[p + 1];
                outRgba[p + 2] = buf[p];
                outRgba[p + 3] = 255;
            }
            selectObject(hdc, oldFont);
            selectObject(hdc, oldBmp);
            if !fontBold.is_null() {
                deleteObject(fontBold);
            }
            if !fontNorm.is_null() {
                deleteObject(fontNorm);
            }
            deleteObject(hBmp);
            deleteDc(hdc);
        }

        Some((bannerH, outRgba))
    }
}

pub fn setClipboardText(text: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        winNative::copyUnicodeText(text)
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        Err("Clipboard text copy is currently supported on Windows.".to_string())
    }
}

pub fn getClipboardSequenceNumber() -> u32 {
    #[cfg(windows)]
    {
        winNative::clipboardSeq()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

pub fn getClipboardText() -> Option<String> {
    #[cfg(windows)]
    {
        winNative::pasteUnicodeText()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn localTimestampString() -> String {
    #[cfg(windows)]
    {
        winNative::localTimestamp()
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("UTC {secs}")
    }
}

fn copyRgbaToClipboard(width: u32, height: u32, rgba: &[u8], compositeWhite: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        winNative::copyDib(width, height, rgba, compositeWhite)
    }
    #[cfg(not(windows))]
    {
        let _ = (width, height, rgba, compositeWhite);
        Err("Clipboard image copy is currently supported on Windows.".to_string())
    }
}

fn stampCaptionBanner(
    width: u32,
    height: u32,
    mut rgba: Vec<u8>,
    lines: &[String],
    darkBanner: bool,
) -> (u32, u32, Vec<u8>) {
    #[cfg(windows)]
    {
        if let Some((bannerH, bannerRgba)) = winNative::renderBannerRgba(width, lines, darkBanner) {
            rgba.extend_from_slice(&bannerRgba);
            return (width, height + bannerH, rgba);
        }
    }
    #[cfg(not(windows))]
    let _ = (lines, darkBanner);
    (width, height, rgba)
}
