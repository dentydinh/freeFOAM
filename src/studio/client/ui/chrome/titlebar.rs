use crate::ui::svgIcons::{SvgIcon, paintSvg};
pub use crate::ui::theme::TITLEBAR_H;
use crate::ui::theme::Tokens;
use crate::ui::toolCommands::ToolAction;
use crate::ui::uiKit::{self, MenuItem, UiDensity, UiMetrics};
use egui::{
    Align, Color32, Id, Key, Layout, Order, PointerButton,
    Rect, Sense, Stroke, Ui, ViewportCommand, pos2, vec2,
};

pub struct TitlebarContext<'a> {
    pub caseName: &'a str,
    pub solverLabel: &'a str,
    pub hasCase: bool,
    pub caseDirty: bool,
    pub canUndo: bool,
    pub canRedo: bool,
    pub toolsOpen: bool,
    pub caseBrowserOpen: bool,
    pub settingsOpen: bool,
}

#[derive(Default)]
pub struct TitlebarEvents {
    pub fileAction: Option<ToolAction>,
    pub triggerUndo: bool,
    pub triggerRedo: bool,
    pub toggleTools: bool,
    pub toggleCaseBrowser: bool,
    pub toggleTheme: bool,
    pub toggleSettings: bool,
}

enum FileMenuEntry {
    Item { icon: SvgIcon, label: &'static str, shortcut: &'static str, danger: bool, action: ToolAction },
    Separator,
}

const FILE_MENU_ENTRIES: [FileMenuEntry; 9] = [
    FileMenuEntry::Item { icon: SvgIcon::FilePlus, label: "New Case", shortcut: "Ctrl+N", danger: false, action: ToolAction::NewCase },
    FileMenuEntry::Item { icon: SvgIcon::FolderOpen, label: "Open Case...", shortcut: "Ctrl+O", danger: false, action: ToolAction::OpenCaseDir },
    FileMenuEntry::Item { icon: SvgIcon::Save, label: "Save Session", shortcut: "Ctrl+S", danger: false, action: ToolAction::SaveSession },
    FileMenuEntry::Separator,
    FileMenuEntry::Item { icon: SvgIcon::Upload, label: "Import CAD...", shortcut: "Ctrl+I", danger: false, action: ToolAction::ImportCadFile },
    FileMenuEntry::Item { icon: SvgIcon::Download, label: "Export OpenFOAM Case (LF)", shortcut: "", danger: false, action: ToolAction::ExportOpenFoamCase },
    FileMenuEntry::Item { icon: SvgIcon::Download, label: "Export Case Archive (.ffca.zst)...", shortcut: "", danger: false, action: ToolAction::ExportCaseArchive },
    FileMenuEntry::Separator,
    FileMenuEntry::Item { icon: SvgIcon::X, label: "Exit", shortcut: "Alt+F4", danger: true, action: ToolAction::ExitApp },
];

fn showFileDropdown(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    barRect: Rect,
    fileBtnRect: Rect,
    fileJustToggled: bool,
    fileMenuOpen: &mut bool,
) -> Option<ToolAction> {
    let x = m.x;
    let gutterW = m.iconS + m.gapX;
    let menuW = FILE_MENU_ENTRIES.iter().filter_map(|e| match e {
        FileMenuEntry::Item { label, shortcut, .. } => {
            let lw = ui.painter().layout_no_wrap((*label).to_string(), m.font(), tokens.textPrimary).size().x;
            let sw = if shortcut.is_empty() { 0.0 } else { ui.painter().layout_no_wrap((*shortcut).to_string(), m.font(), tokens.textMuted).size().x + m.gapX * 2.5 };
            Some(m.padX * 3.0 + gutterW + lw + sw)
        }
        FileMenuEntry::Separator => None,
    }).fold(m.ctrlH * 9.0, f32::max).ceil();

    let anchor = pos2(fileBtnRect.left().round(), (barRect.bottom() + 2.0).round());
    let clampedPos = uiKit::clampPopupRect(anchor, vec2(menuW + 4.0 * x, FILE_MENU_ENTRIES.len() as f32 * m.ctrlH), ui.ctx().content_rect(), x);
    let curMaxId = Id::NULL.with("ffDdCurMaxW");
    let targetWId = Id::NULL.with("ffDdTargetW");
    let mut picked = None;
    let areaResp = egui::Area::new(Id::unique("ff_file_dropdown"))
        .order(Order::Foreground)
        .fixed_pos(clampedPos)
        .show(ui.ctx(), |ui| {
            tokens.floatingWindowFrame(x.round() as i8).show(ui, |ui| {
                ui.set_width(menuW);
                ui.set_min_width(menuW);
                ui.set_max_width(menuW);
                ui.spacing_mut().item_spacing.y = (m.gapY * 0.5).max(1.0);
                let (savedCur, savedTarget) = ui.ctx().data_mut(|d| {
                    let prev = (d.get_temp::<f32>(curMaxId), d.get_temp::<f32>(targetWId));
                    d.insert_temp(curMaxId, menuW);
                    d.insert_temp(targetWId, menuW);
                    prev
                });
                for entry in &FILE_MENU_ENTRIES {
                    match entry {
                        FileMenuEntry::Separator => {
                            let (sepR, _) = ui.allocate_exact_size(vec2(menuW, 2.0 * x), Sense::hover());
                            ui.painter().line_segment([pos2(sepR.left() + x, sepR.center().y), pos2(sepR.right() - x, sepR.center().y)], Stroke::new(1.0, tokens.borderSubtle));
                        }
                        FileMenuEntry::Item { icon, label, shortcut, danger, action } => {
                            if uiKit::menuItem(ui, tokens, m, MenuItem { icon: Some(*icon), shortcut, danger: *danger, ..MenuItem::new(label) }) {
                                picked = Some(action.clone());
                                *fileMenuOpen = false;
                            }
                        }
                    }
                }
                ui.ctx().data_mut(|d| {
                    match savedCur { Some(v) => { d.insert_temp(curMaxId, v); } None => { d.remove_temp::<f32>(curMaxId); } }
                    match savedTarget { Some(v) => { d.insert_temp(targetWId, v); } None => { d.remove_temp::<f32>(targetWId); } }
                });
            });
        });

    let escPressed = ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
    let outsideClick = !fileJustToggled && ui.ctx().input(|i| {
        i.pointer.primary_pressed() && i.pointer.interact_pos().is_some_and(|p| !areaResp.response.rect.contains(p) && !fileBtnRect.contains(p))
    });
    if escPressed || outsideClick {
        *fileMenuOpen = false;
    }
    picked
}

pub fn showTitlebar(ui: &mut Ui, tokens: Tokens, state: &TitlebarContext<'_>, fileMenuOpen: &mut bool) -> TitlebarEvents {
    let mut events = TitlebarEvents::default();
    let m = UiMetrics::forUi(ui, UiDensity::Inline);
    let x = m.x;
    let barRect = ui.max_rect();
    let barH = barRect.height().max(TITLEBAR_H);
    let bodyH = ui.text_style_height(&egui::TextStyle::Body);
    let captionW = (barH * 1.2).max(m.ctrlH + 2.0 * x);
    let captionsTotalW = captionW * 3.0;
    let capIconSz = (bodyH * 0.85).clamp(2.5 * x, 4.0 * x);
    let sidePad = (m.gapX * 1.5).round();

    ui.painter().rect_filled(barRect, 0.0, tokens.appBar);
    ui.painter().line_segment([pos2(barRect.left(), barRect.bottom()), pos2(barRect.right(), barRect.bottom())], Stroke::new(1.0, tokens.borderSubtle));

    let dragRect = Rect::from_min_max(barRect.min, pos2((barRect.right() - captionsTotalW).max(barRect.left()), barRect.bottom()));
    let dragResp = ui.interact(dragRect, Id::unique("ff_titlebar_drag"), Sense::click_and_drag());
    if dragResp.double_clicked() {
        let isMax = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!isMax));
    } else if dragResp.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let contentRect = dragRect.shrink2(vec2(sidePad, 0.0));
    let mut fileBtnRect = Rect::NOTHING;
    let mut fileJustToggled = false;
    let mut leftEndX = contentRect.left();

    ui.scope_builder(egui::UiBuilder::new().max_rect(contentRect).layout(Layout::left_to_right(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = m.gapX * 0.65;
        let (fRect, fResp) = uiKit::brandMenuBtn(ui, tokens, m, *fileMenuOpen);
        fileBtnRect = fRect;
        if fResp.clicked() {
            *fileMenuOpen = !*fileMenuOpen;
            fileJustToggled = true;
        }
        uiKit::toolbarSep(ui, tokens, m, m.ctrlH);
        let saveResp = uiKit::iconBtn(ui, tokens, m, SvgIcon::Save, false, None, "");
        if state.caseDirty {
            let dotPos = pos2(saveResp.rect.right() - 1.15 * x, saveResp.rect.top() + 1.15 * x);
            ui.painter().circle(dotPos, (x * 0.72).clamp(2.4, 3.4), tokens.warn, Stroke::new(1.0, tokens.appBar));
        }
        if saveResp.clicked() {
            events.fileAction = Some(ToolAction::SaveSession);
            *fileMenuOpen = false;
        }
        ui.add_enabled_ui(state.canUndo, |ui| {
            if uiKit::iconBtn(ui, tokens, m, SvgIcon::UndoCad, false, None, "").clicked() {
                events.triggerUndo = true;
                *fileMenuOpen = false;
            }
        });
        ui.add_enabled_ui(state.canRedo, |ui| {
            if uiKit::iconBtn(ui, tokens, m, SvgIcon::RedoCad, false, None, "").clicked() {
                events.triggerRedo = true;
                *fileMenuOpen = false;
            }
        });
        uiKit::toolbarSep(ui, tokens, m, m.ctrlH);
        if uiKit::pillBtn(ui, tokens, m, "Tools", Some(SvgIcon::PatternGrid), state.toolsOpen.then_some(tokens.accent), "").clicked() {
            events.toggleTools = true;
            *fileMenuOpen = false;
        }
        leftEndX = ui.min_rect().right();
    });

    let mut rightStartX = contentRect.right();
    ui.scope_builder(egui::UiBuilder::new().max_rect(contentRect).layout(Layout::right_to_left(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = m.gapX * 0.65;
        uiKit::toolbarSep(ui, tokens, m, m.ctrlH);
        if uiKit::iconBtn(ui, tokens, m, SvgIcon::Cog, state.settingsOpen, Some(tokens.accent), "").clicked() {
            events.toggleSettings = true;
            *fileMenuOpen = false;
        }
        let themeIcon = if tokens.dark { SvgIcon::Sun } else { SvgIcon::Moon };
        if uiKit::iconBtn(ui, tokens, m, themeIcon, false, None, "").clicked() {
            events.toggleTheme = true;
            *fileMenuOpen = false;
        }
        rightStartX = ui.min_rect().left();
    });

    if uiKit::titlebarCasePill(
        ui,
        tokens,
        m,
        state.caseName,
        state.solverLabel,
        state.hasCase,
        state.caseDirty,
        state.caseBrowserOpen,
        barRect,
        leftEndX + m.gapX * 2.0,
        rightStartX - m.gapX * 2.0,
        *fileMenuOpen,
    ) {
        events.toggleCaseBrowser = true;
        *fileMenuOpen = false;
    }

    let isMax = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    for (idx, kind) in [0u8, 1, 2].into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(barRect.right() - captionsTotalW + idx as f32 * captionW, barRect.top()), vec2(captionW, barH));
        let resp = ui.interact(r, Id::unique(("ff_caption", kind)), Sense::click());
        let bg = if resp.hovered() { if kind == 2 { crate::ui::theme::windowCloseHoverBg() } else { tokens.hover } } else { Color32::TRANSPARENT };
        ui.painter().rect_filled(r, 0.0, bg);
        let ink = if resp.hovered() && kind == 2 { Color32::WHITE } else { tokens.textPrimary };
        let icon = match kind { 0 => SvgIcon::Minimize, 1 => if isMax { SvgIcon::Restore } else { SvgIcon::Maximize }, _ => SvgIcon::X };
        paintSvg(ui.painter(), Rect::from_center_size(r.center(), vec2(capIconSz, capIconSz)), icon, ink);
        if resp.clicked() {
            match kind {
                0 => ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true)),
                1 => ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!isMax)),
                _ => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
            }
        }
    }

    if *fileMenuOpen && fileBtnRect != Rect::NOTHING
        && let Some(act) = showFileDropdown(ui, tokens, m, barRect, fileBtnRect, fileJustToggled, fileMenuOpen)
    {
        events.fileAction = Some(act);
    }

    events
}
