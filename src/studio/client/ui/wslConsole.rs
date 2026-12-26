use crate::ui::dialogs::DialogShell;
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::{Tokens, ansiIndexedColor, ansiPalette16, ansiSpecColor, withAlpha};
use crate::ui::uiKit::{self, UiDensity, UiMetrics};
use alacritty_terminal::Term;
use alacritty_terminal::event::{Event as TermEvent, EventListener};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags as CellFlags;
use alacritty_terminal::term::{Config as TermConfig, TermMode};
use alacritty_terminal::vte::ansi::{Color as AnsiColor, NamedColor, Processor};
use egui::epaint::RectShape;
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Key, Modifiers, MouseWheelUnit, Order,
    PointerButton, Pos2, Rect, Shape, Ui, Vec2, pos2, vec2,
};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct ConsoleLine {
    pub text: String,
    pub ansiPrefix: &'static str,
}

impl ConsoleLine {
    pub fn plain(text: impl Into<String>, _fg: Option<[u8; 3]>, _bold: bool) -> Self {
        Self {
            text: text.into(),
            ansiPrefix: "",
        }
    }

    pub fn systemOk(msg: impl Into<String>) -> Self {
        Self {
            text: msg.into(),
            ansiPrefix: "\x1b[32m",
        }
    }

    pub fn systemWarn(msg: impl Into<String>) -> Self {
        Self {
            text: msg.into(),
            ansiPrefix: "\x1b[33m",
        }
    }

    pub fn systemErr(msg: impl Into<String>) -> Self {
        Self {
            text: msg.into(),
            ansiPrefix: "\x1b[31m",
        }
    }

    pub fn systemInfo(msg: impl Into<String>) -> Self {
        Self {
            text: msg.into(),
            ansiPrefix: "\x1b[36m",
        }
    }
}

#[derive(Clone, Default)]
struct TermEventQueue(Arc<Mutex<Vec<TermEvent>>>);

impl TermEventQueue {
    fn drain(&self) -> Vec<TermEvent> {
        self.0
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }
}

impl EventListener for TermEventQueue {
    fn send_event(&self, event: TermEvent) {
        if let Ok(mut g) = self.0.lock() {
            g.push(event);
        }
    }
}

struct GridSize {
    cols: usize,
    rows: usize,
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

#[derive(Clone, Default)]
struct CachedRow {
    job: Option<LayoutJob>,
    bgRects: Vec<(f32, f32, Color32)>,
}

pub struct WslConsoleState {
    term: Term<TermEventQueue>,
    processor: Processor,
    eventQueue: TermEventQueue,
    pendingPtyWrites: Vec<String>,
    pendingClipboard: Option<String>,
    revision: u64,
    termCols: usize,
    termRows: usize,
    cellW: f32,
    cellH: f32,
    selecting: bool,
    scrollPixels: f32,
    viewScroll: usize,
    cachedRevision: u64,
    cachedCols: usize,
    cachedRows: usize,
    cachedFirstLine: i32,
    cachedDark: bool,
    cachedRowsData: Vec<CachedRow>,
    pub input: String,
    pub cmdHistory: Vec<String>,
    pub historyCursor: Option<usize>,
    pub collapsedLines: usize,
    pub expanded: bool,
    pub poppedOut: bool,
    pub wslDistroName: Option<String>,
    pub ptyUser: String,
    pub ptyHost: String,
    pub ptyHome: String,
    pub ptyCwd: String,
    pub dragOffset: Vec2,
}

impl Default for WslConsoleState {
    fn default() -> Self {
        let eventQueue = TermEventQueue::default();
        let cfg = TermConfig {
            scrolling_history: 4000,
            ..TermConfig::default()
        };
        let initSz = GridSize { cols: 120, rows: 24 };
        let term = Term::new(cfg, &initSz, eventQueue.clone());
        Self {
            term,
            processor: Processor::new(),
            eventQueue,
            pendingPtyWrites: Vec::new(),
            pendingClipboard: None,
            revision: 1,
            termCols: 120,
            termRows: 24,
            cellW: 7.0,
            cellH: 14.0,
            selecting: false,
            scrollPixels: 0.0,
            viewScroll: 0,
            cachedRevision: 0,
            cachedCols: 0,
            cachedRows: 0,
            cachedFirstLine: 0,
            cachedDark: true,
            cachedRowsData: Vec::new(),
            input: String::new(),
            cmdHistory: Vec::new(),
            historyCursor: None,
            collapsedLines: 5,
            expanded: false,
            poppedOut: false,
            wslDistroName: None,
            ptyUser: String::new(),
            ptyHost: String::new(),
            ptyHome: String::new(),
            ptyCwd: String::new(),
            dragOffset: Vec2::ZERO,
        }
    }
}

impl WslConsoleState {
    pub fn pushPtyBytes(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.processor.advance(&mut self.term, bytes);
        self.revision = self.revision.wrapping_add(1);
        for ev in self.eventQueue.drain() {
            match ev {
                TermEvent::Title(title) => self.parseTitleCwd(&title),
                TermEvent::PtyWrite(reply) => self.pendingPtyWrites.push(reply),
                TermEvent::ClipboardStore(_, text) => self.pendingClipboard = Some(text),
                _ => {}
            }
        }
    }

    pub fn takePendingPtyWrites(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pendingPtyWrites)
    }

    fn parseTitleCwd(&mut self, title: &str) {
        if let Some(rest) = title.strip_prefix("ffcwd|") {
            let mut parts = rest.splitn(4, '|');
            if let (Some(u), Some(h), Some(hm), Some(cwd)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            {
                if !u.is_empty() {
                    self.ptyUser = u.to_string();
                }
                if !h.is_empty() {
                    self.ptyHost = h.to_string();
                }
                if !hm.is_empty() {
                    self.ptyHome = hm.to_string();
                }
                if !cwd.is_empty() {
                    self.ptyCwd = cwd.to_string();
                }
            }
            return;
        }
        if let Some((left, right)) = title.split_once(": ") {
            let cwd = right.trim();
            if !cwd.is_empty() && (cwd.starts_with('/') || cwd.starts_with('~')) {
                if let Some((u, h)) = left.split_once('@') {
                    self.ptyUser = u.trim().to_string();
                    self.ptyHost = h.trim().to_string();
                }
                self.ptyCwd = cwd.to_string();
            }
        }
    }

    pub fn shortCwd(&self) -> String {
        if self.ptyCwd.is_empty() {
            return "~".to_string();
        }
        let home = self.ptyHome.trim_end_matches('/');
        if !home.is_empty() {
            if self.ptyCwd == home {
                return "~".to_string();
            }
            if let Some(rest) = self.ptyCwd.strip_prefix(home)
                && rest.starts_with('/')
            {
                return format!("~{rest}");
            }
        }
        self.ptyCwd.clone()
    }

    pub fn promptParts(&self) -> (String, String) {
        let userHost = if !self.ptyUser.is_empty() && !self.ptyHost.is_empty() {
            format!("{}@{}", self.ptyUser, self.ptyHost)
        } else if let Some(ref d) = self.wslDistroName {
            d.clone()
        } else {
            "WSL".to_string()
        };
        (userHost, self.shortCwd())
    }

    pub fn pushLine(&mut self, line: ConsoleLine) {
        let formatted = if line.ansiPrefix.is_empty() {
            format!("\r\n{}\r\n", line.text)
        } else {
            format!("\r\n{}{}\x1b[0m\r\n", line.ansiPrefix, line.text)
        };
        self.pushPtyBytes(formatted.as_bytes());
    }

    pub fn pushSemantic(&mut self, msg: impl Into<String>) {
        let s = msg.into();
        let lc = s.to_ascii_lowercase();
        let line = if lc.contains("error")
            || lc.contains("failed")
            || lc.contains("unreachable")
            || lc.contains("rejected")
        {
            ConsoleLine::systemErr(s)
        } else if lc.contains("warn") || lc.contains("offline") || lc.contains("cancelled") {
            ConsoleLine::systemWarn(s)
        } else if lc.contains("connected")
            || lc.contains("loaded")
            || lc.contains("saved")
            || lc.contains("exported")
            || lc.contains("created")
        {
            ConsoleLine::systemOk(s)
        } else if s.starts_with("Command: <") {
            ConsoleLine::systemInfo(s)
        } else {
            ConsoleLine::plain(s, None, false)
        };
        self.pushLine(line);
    }

    pub fn clearScreenAndHome(&mut self) {
        self.processor.advance(&mut self.term, b"\x1b[H\x1b[2J\x1b[3J");
        self.term.selection = None;
        self.viewScroll = 0;
        self.revision = self.revision.wrapping_add(1);
    }

    fn lastActiveLine(&self) -> i32 {
        let grid = self.term.grid();
        let mut last = grid.cursor.point.line.0;
        let cols = grid.columns();
        for l in (last + 1)..(grid.screen_lines() as i32) {
            let r = &grid[Line(l)];
            if (0..cols).any(|c| r[Column(c)].c != ' ') {
                last = l;
            }
        }
        last
    }

    fn visibleLineWindow(&self, viewRows: usize) -> (i32, usize) {
        if self.term.mode().contains(TermMode::ALT_SCREEN) {
            return (0, 0);
        }
        let grid = self.term.grid();
        let topLine = grid.topmost_line().0;
        let botLine = self.lastActiveLine();
        let total = (botLine - topLine + 1).max(0) as usize;
        let maxScroll = total.saturating_sub(viewRows);
        let off = self.viewScroll.min(maxScroll);
        let firstLine = if total <= viewRows {
            topLine
        } else {
            botLine - viewRows as i32 + 1 - off as i32
        };
        (firstLine, maxScroll)
    }

    fn resetScrollToBottom(&mut self) {
        if self.viewScroll != 0 {
            self.viewScroll = 0;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    fn selectAll(&mut self) {
        let grid = self.term.grid();
        let start = Point::new(grid.topmost_line(), Column(0));
        let end = Point::new(
            Line(self.lastActiveLine()),
            Column(grid.columns().saturating_sub(1)),
        );
        let mut sel = Selection::new(SelectionType::Lines, start, Side::Left);
        sel.update(end, Side::Right);
        self.term.selection = Some(sel);
        self.revision = self.revision.wrapping_add(1);
    }

    fn clearSelection(&mut self) {
        if self.term.selection.is_some() {
            self.term.selection = None;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn dumpScrollbackText(&self) -> String {
        let grid = self.term.grid();
        let top = grid.topmost_line().0;
        let bot = self.lastActiveLine();
        let cols = grid.columns();
        let mut out = String::new();
        for l in top..=bot {
            let row = &grid[Line(l)];
            let mut lineBuf = String::with_capacity(cols);
            for c in 0..cols {
                lineBuf.push(row[Column(c)].c);
            }
            let trimmed = lineBuf.trim_end();
            out.push_str(trimmed);
            out.push('\n');
        }
        out
    }

    fn scrollBy(&mut self, delta: i32, viewRows: usize, events: &mut WslConsoleEvents) {
        if delta == 0 {
            return;
        }
        if self
            .term
            .mode()
            .contains(TermMode::ALTERNATE_SCROLL | TermMode::ALT_SCREEN)
        {
            let seq = if delta > 0 { "\x1bOA" } else { "\x1bOB" };
            events.rawInput.push(seq.repeat(delta.unsigned_abs() as usize));
            return;
        }
        let (_, maxScroll) = self.visibleLineWindow(viewRows);
        let next = (self.viewScroll as i32 + delta).clamp(0, maxScroll as i32) as usize;
        if next != self.viewScroll {
            self.viewScroll = next;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn recordHistory(&mut self, cmd: &str) {
        let trimmed = cmd.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.cmdHistory.last().map(String::as_str) != Some(trimmed) {
            self.cmdHistory.push(trimmed.to_string());
            if self.cmdHistory.len() > 200 {
                self.cmdHistory.remove(0);
            }
        }
        self.historyCursor = None;
    }
}

pub struct WslConsoleEvents {
    pub submittedCmd: Option<String>,
    pub rawInput: Vec<String>,
    pub resize: Option<(u16, u16)>,
    pub sendCtrlC: bool,
    pub hideRequested: bool,
    pub exportConsoleLog: bool,
}

pub fn showWslConsole(
    ctx: &egui::Context,
    viewportRect: Rect,
    tokens: Tokens,
    visible: bool,
    wslConnected: bool,
    state: &mut WslConsoleState,
) -> WslConsoleEvents {
    let mut events = WslConsoleEvents {
        submittedCmd: None,
        rawInput: Vec::new(),
        resize: None,
        sendCtrlC: false,
        hideRequested: false,
        exportConsoleLog: false,
    };

    if let Some(clip) = state.pendingClipboard.take() {
        ctx.copy_text(clip);
    }

    if !visible && !state.poppedOut {
        return events;
    }

    if state.poppedOut {
        let title = state
            .wslDistroName
            .clone()
            .unwrap_or_else(|| "WSL".to_string());
        let closed = DialogShell::showPopoutViewport(
            ctx,
            "ffWslConsolePopout",
            &title,
            [780.0, 440.0],
            tokens,
            |_vctx, ui| {
                let m = UiMetrics::forUi(ui, UiDensity::Inline);
                let dotCol = if wslConnected { tokens.ok } else { tokens.warn };
                let label = if wslConnected {
                    state.wslDistroName.as_deref().unwrap_or("WSL")
                } else {
                    "Offline"
                };
                uiKit::statusBadge(ui, tokens, m, None, dotCol, label, false, "");
                ui.separator();
                let bodyH = (ui.available_height() - m.rowH - 18.0).max(120.0);
                renderTerminalSurface(ui, tokens, m, state, bodyH, 12.0, true, &mut events);
                ui.separator();
                renderInputBar(ui, tokens, state, true, wslConnected, &mut events);
            },
        );
        if closed {
            state.poppedOut = false;
        }
        return events;
    }

    let x = UiMetrics::fromBodyH(14.0, UiDensity::Inline).x;
    let pad = 3.0 * x;
    let cmdW = (viewportRect.width() - pad * 2.0).clamp(115.0 * x, 215.0 * x);
    let defaultX = viewportRect.center().x - cmdW * 0.5;
    let defaultY = viewportRect.bottom() - 2.0 * x;
    let clampedX = (defaultX + state.dragOffset.x).clamp(
        viewportRect.left() + x,
        (viewportRect.right() - cmdW - x).max(viewportRect.left() + x),
    );
    let clampedY = (defaultY + state.dragOffset.y)
        .clamp(viewportRect.top() + 18.0 * x, viewportRect.bottom() - x);
    let bottomLeft = pos2(clampedX, clampedY);

    egui::Area::new(Id::unique("ffWslDock"))
        .order(Order::Middle)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(bottomLeft)
        .show(ctx, |ui| {
            let m = UiMetrics::forUi(ui, UiDensity::Inline);
            let ux = m.x;
            ui.set_width(cmdW);
            ui.spacing_mut().item_spacing.y = ux;

            if state.expanded {
                let maxHistH =
                    (bottomLeft.y - viewportRect.top() - 12.0 * ux).clamp(32.0 * ux, 68.0 * ux);
                uiKit::floatingPanel(ui, tokens, m, cmdW, Some(maxHistH), 242, |ui| {
                    let dotCol = if wslConnected { tokens.ok } else { tokens.warn };
                    let label = if wslConnected {
                        state.wslDistroName.as_deref().unwrap_or("WSL")
                    } else {
                        "Offline"
                    };
                    uiKit::statusBadge(ui, tokens, m, None, dotCol, label, false, "");
                    ui.separator();
                    let gridH = ui.available_height().max(80.0);
                    renderTerminalSurface(ui, tokens, m, state, gridH, 11.5, true, &mut events);
                });
            } else if state.collapsedLines > 0 {
                let fontId = FontId::monospace(11.0);
                let rowH = ui.fonts_mut(|f| f.row_height(&fontId)).max(14.0);
                let previewH = (state.collapsedLines.min(20) as f32 * rowH + 2.5 * ux).max(rowH);
                uiKit::floatingPanel(ui, tokens, m, cmdW, Some(previewH), 228, |ui| {
                    let gridH = ui.available_height().max(rowH);
                    renderTerminalSurface(ui, tokens, m, state, gridH, 11.0, false, &mut events);
                });
            }

            uiKit::floatingPanel(ui, tokens, m, cmdW, None, 244, |ui| {
                renderInputBar(ui, tokens, state, false, wslConnected, &mut events);
            });
        });

    events
}

fn renderTerminalSurface(
    ui: &mut Ui,
    tokens: Tokens,
    _m: UiMetrics,
    state: &mut WslConsoleState,
    height: f32,
    fontSize: f32,
    resizePty: bool,
    events: &mut WslConsoleEvents,
) {
    let fontId = FontId::monospace(fontSize);
    let (cellW, cellH) = ui.fonts_mut(|f| {
        (
            f.glyph_width(&fontId, 'm').max(5.0),
            f.row_height(&fontId).max(12.0),
        )
    });
    let availW = ui.available_width().max(cellW * 20.0);
    let cols = ((availW / cellW).floor() as usize).clamp(20, 320);
    let viewRows = ((height / cellH).floor() as usize).clamp(1, 160);
    let ptyRows = if resizePty {
        viewRows.max(8)
    } else {
        state.termRows
    };

    if cols != state.termCols
        || ptyRows != state.termRows
        || (cellW - state.cellW).abs() > 0.05
        || (cellH - state.cellH).abs() > 0.05
    {
        let gridChanged = cols != state.termCols || ptyRows != state.termRows;
        state.termCols = cols;
        state.termRows = ptyRows;
        state.cellW = cellW;
        state.cellH = cellH;
        if gridChanged {
            state.term.resize(GridSize {
                cols,
                rows: ptyRows,
            });
            events.resize = Some((cols as u16, ptyRows as u16));
        }
        state.revision = state.revision.wrapping_add(1);
    }

    let (mut firstGridLine, maxScroll) = state.visibleLineWindow(viewRows);
    if state.viewScroll > maxScroll {
        state.viewScroll = maxScroll;
        firstGridLine = state.visibleLineWindow(viewRows).0;
    }

    let (resp, painter) = ui.allocate_painter(vec2(availW, height), egui::Sense::click_and_drag());
    let rect = resp.rect;
    let termId = resp.id;

    if resp.clicked() || resp.drag_started() {
        ui.memory_mut(|mem| mem.request_focus(termId));
    }

    let hovered = resp.contains_pointer();
    let focused = ui.memory(|mem| mem.has_focus(termId));

    let posToPoint = |pos: Pos2, baseLine: i32| -> (Point, Side) {
        let relX = (pos.x - rect.min.x).max(0.0);
        let relY = (pos.y - rect.min.y).max(0.0);
        let col = ((relX / cellW).floor() as usize).min(cols.saturating_sub(1));
        let row = ((relY / cellH).floor() as usize).min(viewRows.saturating_sub(1));
        let frac = (relX % cellW) / cellW;
        let side = if frac > 0.5 { Side::Right } else { Side::Left };
        (Point::new(Line(baseLine + row as i32), Column(col)), side)
    };

    if hovered || focused || state.selecting {
        let inputEvents = ui.input(|i| i.events.clone());
        for ev in inputEvents {
            match ev {
                egui::Event::MouseWheel { unit, delta, .. } if hovered => {
                    let lines = match unit {
                        MouseWheelUnit::Line => {
                            let step = delta.y * 3.0;
                            if step > 0.0 {
                                step.ceil() as i32
                            } else {
                                step.floor() as i32
                            }
                        }
                        MouseWheelUnit::Point => {
                            state.scrollPixels += delta.y * 1.5;
                            let l = (state.scrollPixels / cellH).trunc() as i32;
                            state.scrollPixels -= l as f32 * cellH;
                            l
                        }
                        MouseWheelUnit::Page => {
                            if delta.y > 0.0 {
                                viewRows as i32
                            } else {
                                -(viewRows as i32)
                            }
                        }
                    };
                    state.scrollBy(lines, viewRows, events);
                    firstGridLine = state.visibleLineWindow(viewRows).0;
                }
                egui::Event::PointerButton {
                    button: PointerButton::Primary,
                    pressed,
                    pos,
                    ..
                } if hovered || state.selecting => {
                    let (pt, side) = posToPoint(pos, firstGridLine);
                    if pressed {
                        state.selecting = true;
                        let selType = if resp.double_clicked() {
                            SelectionType::Semantic
                        } else if resp.triple_clicked() {
                            SelectionType::Lines
                        } else {
                            SelectionType::Simple
                        };
                        state.term.selection = Some(Selection::new(selType, pt, side));
                        state.revision = state.revision.wrapping_add(1);
                    } else {
                        state.selecting = false;
                        if resp.double_clicked() {
                            state.term.selection =
                                Some(Selection::new(SelectionType::Semantic, pt, side));
                            state.revision = state.revision.wrapping_add(1);
                        } else if resp.triple_clicked() {
                            state.term.selection =
                                Some(Selection::new(SelectionType::Lines, pt, side));
                            state.revision = state.revision.wrapping_add(1);
                        }
                    }
                }
                egui::Event::PointerMoved(pos) if state.selecting => {
                    let (pt, side) = posToPoint(pos, firstGridLine);
                    if let Some(ref mut sel) = state.term.selection {
                        sel.update(pt, side);
                        state.revision = state.revision.wrapping_add(1);
                    }
                }
                egui::Event::Copy if focused => {
                    if let Some(sel) = state.term.selection_to_string()
                        && !sel.is_empty()
                    {
                        ui.ctx().copy_text(sel);
                        state.clearSelection();
                    } else {
                        events.sendCtrlC = true;
                    }
                }
                egui::Event::Paste(text) if focused => {
                    if !text.is_empty() {
                        state.resetScrollToBottom();
                        events
                            .rawInput
                            .push(text.replace("\r\n", "\r").replace('\n', "\r"));
                    }
                }
                egui::Event::Text(text) if focused => {
                    if !text.is_empty() {
                        state.resetScrollToBottom();
                        events.rawInput.push(text);
                    }
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if focused => {
                    handleTerminalKey(key, modifiers, ui.ctx(), state, viewRows, events);
                    firstGridLine = state.visibleLineWindow(viewRows).0;
                }
                _ => {}
            }
        }
    }

    uiKit::contextMenu(&resp, tokens, |ui, cm| {
        let selText = state.term.selection_to_string().filter(|s| !s.is_empty());
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::FileText),
                shortcut: "Ctrl+C",
                enabled: selText.is_some(),
                ..uiKit::MenuItem::new("Copy")
            },
        ) && let Some(txt) = selText
        {
            ui.ctx().copy_text(txt);
            state.clearSelection();
        }
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::FilePlus),
                shortcut: "Ctrl+V",
                ..uiKit::MenuItem::new("Paste")
            },
        ) {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            ui.memory_mut(|mem| mem.request_focus(termId));
        }
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::BoxSelect),
                ..uiKit::MenuItem::new("Select All")
            },
        ) {
            state.selectAll();
        }
        ui.separator();
        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
            uiKit::rowLabel(ui, tokens, rm, "Preview Lines", tokens.textPrimary, false, false, false);
            let mut lines = state.collapsedLines;
            if uiKit::dragUsize(
                ui,
                tokens,
                rm,
                &mut lines,
                0..=20,
                "",
                "L",
                "Collapsed preview lines (0..20)",
            ) {
                state.collapsedLines = lines;
            }
        });
        ui.separator();
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::Download),
                ..uiKit::MenuItem::new("Export Console to Log")
            },
        ) {
            events.exportConsoleLog = true;
        }
        ui.separator();
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::Ban),
                shortcut: "Ctrl+C",
                ..uiKit::MenuItem::new("Send Interrupt")
            },
        ) {
            events.sendCtrlC = true;
        }
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::Trash),
                danger: true,
                ..uiKit::MenuItem::new("Clear Terminal")
            },
        ) {
            state.clearScreenAndHome();
            events.rawInput.push("\x0c".into());
        }
    });

    firstGridLine = state.visibleLineWindow(viewRows).0;
    if state.cachedRevision != state.revision
        || state.cachedCols != cols
        || state.cachedRows != viewRows
        || state.cachedFirstLine != firstGridLine
        || state.cachedDark != tokens.dark
        || state.cachedRowsData.len() != viewRows
    {
        rebuildCachedRows(state, tokens, &fontId, cols, viewRows, firstGridLine);
    }

    let mut shapes = Vec::with_capacity(viewRows * 2 + 1);
    for (rowIdx, rowData) in state.cachedRowsData.iter().enumerate() {
        let y = rect.min.y + rowIdx as f32 * cellH;
        for &(xOff, w, col) in &rowData.bgRects {
            shapes.push(Shape::Rect(RectShape::filled(
                Rect::from_min_size(pos2(rect.min.x + xOff, y), vec2(w + 0.5, cellH + 0.5)),
                CornerRadius::ZERO,
                col,
            )));
        }
        if let Some(ref job) = rowData.job {
            let galley = painter.layout_job(job.clone());
            shapes.push(Shape::galley(pos2(rect.min.x, y), galley, Color32::WHITE));
        }
    }

    if focused && state.term.mode().contains(TermMode::SHOW_CURSOR) {
        let pt = state.term.grid().cursor.point;
        let row = pt.line.0 - firstGridLine;
        if row >= 0 && row < viewRows as i32 && pt.column.0 < cols {
            let cx = rect.min.x + pt.column.0 as f32 * cellW;
            let cy = rect.min.y + row as f32 * cellH;
            shapes.push(Shape::Rect(RectShape::filled(
                Rect::from_min_size(pos2(cx, cy), vec2(2.0, cellH)),
                CornerRadius::ZERO,
                tokens.accent,
            )));
        }
    }

    painter.extend(shapes);
}

fn rebuildCachedRows(
    state: &mut WslConsoleState,
    tokens: Tokens,
    fontId: &FontId,
    cols: usize,
    rows: usize,
    firstGridLine: i32,
) {
    let defaultFg = tokens.textPrimary;
    let selBg = withAlpha(tokens.accent, 6);
    let cellW = state.cellW;
    let grid = state.term.grid();
    let selRange = state.term.selection.as_ref().and_then(|s| s.to_range(&state.term));
    let availCols = grid.columns().min(cols);
    let mut rowsOut = Vec::with_capacity(rows);

    for screenRow in 0..rows {
        let gridLine = Line(firstGridLine + screenRow as i32);
        if gridLine < grid.topmost_line() || gridLine > grid.bottommost_line() {
            rowsOut.push(CachedRow::default());
            continue;
        }
        let row = &grid[gridLine];
        let mut lastNonBlank = 0usize;
        for col in (0..availCols).rev() {
            let c = &row[Column(col)];
            let pt = Point::new(gridLine, Column(col));
            let selected = selRange.is_some_and(|r| r.contains(pt));
            if c.c != ' '
                || c.bg != AnsiColor::Named(NamedColor::Background)
                || c.flags.contains(CellFlags::INVERSE)
                || selected
            {
                lastNonBlank = col + 1;
                break;
            }
        }
        if lastNonBlank == 0 {
            rowsOut.push(CachedRow::default());
            continue;
        }

        let mut job = LayoutJob::default();
        let mut bgRects: Vec<(f32, f32, Color32)> = Vec::new();
        let mut runText = String::with_capacity(lastNonBlank);
        let mut runFg: Option<Color32> = None;

        for col in 0..lastNonBlank {
            let c = &row[Column(col)];
            let flags = c.flags;
            if flags.contains(CellFlags::WIDE_CHAR_SPACER) {
                continue;
            }
            let pt = Point::new(gridLine, Column(col));
            let selected = selRange.is_some_and(|r| r.contains(pt));
            let mut fg = resolveAnsiColor(c.fg, defaultFg, flags.contains(CellFlags::BOLD), tokens.dark);
            let rawBg = resolveAnsiColor(c.bg, Color32::TRANSPARENT, false, tokens.dark);
            let mut bg = if !tokens.dark
                && !flags.contains(CellFlags::INVERSE)
                && rawBg != Color32::TRANSPARENT
            {
                withAlpha(rawBg, 4)
            } else {
                rawBg
            };
            if flags.intersects(CellFlags::DIM | CellFlags::DIM_BOLD) {
                fg = fg.linear_multiply(0.7);
            }
            if flags.contains(CellFlags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
                if bg == Color32::TRANSPARENT {
                    bg = defaultFg;
                }
                if fg == Color32::TRANSPARENT {
                    fg = tokens.panelBg;
                }
            }
            let effBg = if selected {
                Some(selBg)
            } else if bg != Color32::TRANSPARENT {
                Some(bg)
            } else {
                None
            };
            if let Some(bgCol) = effBg {
                let x0 = col as f32 * cellW;
                let w = if flags.contains(CellFlags::WIDE_CHAR) {
                    cellW * 2.0
                } else {
                    cellW
                };
                if let Some(last) = bgRects.last_mut()
                    && last.2 == bgCol
                    && (last.0 + last.1 - x0).abs() < 0.5
                {
                    last.1 += w;
                } else {
                    bgRects.push((x0, w, bgCol));
                }
            }

            if runFg != Some(fg) {
                if !runText.is_empty()
                    && let Some(prevFg) = runFg
                {
                    job.append(&runText, 0.0, TextFormat::simple(fontId.clone(), prevFg));
                    runText.clear();
                }
                runFg = Some(fg);
            }
            runText.push(if c.c == '\0' { ' ' } else { c.c });
        }
        if !runText.is_empty()
            && let Some(prevFg) = runFg
        {
            job.append(&runText, 0.0, TextFormat::simple(fontId.clone(), prevFg));
        }

        let rowJob = if job.text.is_empty() { None } else { Some(job) };
        rowsOut.push(CachedRow { job: rowJob, bgRects });
    }

    state.cachedRevision = state.revision;
    state.cachedCols = cols;
    state.cachedRows = rows;
    state.cachedFirstLine = firstGridLine;
    state.cachedDark = tokens.dark;
    state.cachedRowsData = rowsOut;
}

fn handleTerminalKey(
    key: Key,
    modifiers: Modifiers,
    ctx: &egui::Context,
    state: &mut WslConsoleState,
    viewRows: usize,
    events: &mut WslConsoleEvents,
) {
    if modifiers.ctrl && !modifiers.alt {
        match key {
            Key::C => {
                if let Some(sel) = state.term.selection_to_string()
                    && !sel.is_empty()
                {
                    ctx.copy_text(sel);
                    state.clearSelection();
                } else if !modifiers.shift {
                    events.sendCtrlC = true;
                }
                return;
            }
            Key::L => {
                state.clearScreenAndHome();
                events.rawInput.push("\x0c".into());
                return;
            }
            Key::D => {
                events.rawInput.push("\x04".into());
                return;
            }
            Key::A => {
                if modifiers.shift {
                    state.selectAll();
                } else {
                    events.rawInput.push("\x01".into());
                }
                return;
            }
            Key::E => {
                events.rawInput.push("\x05".into());
                return;
            }
            Key::U => {
                events.rawInput.push("\x15".into());
                return;
            }
            Key::W => {
                events.rawInput.push("\x17".into());
                return;
            }
            Key::R => {
                events.rawInput.push("\x12".into());
                return;
            }
            _ => {}
        }
    }

    let appCursor = state.term.mode().contains(TermMode::APP_CURSOR);
    let seq: Option<&'static str> = match key {
        Key::Enter => Some("\r"),
        Key::Backspace => Some("\x7f"),
        Key::Tab => Some("\t"),
        Key::Escape => Some("\x1b"),
        Key::ArrowUp => Some(if appCursor { "\x1bOA" } else { "\x1b[A" }),
        Key::ArrowDown => Some(if appCursor { "\x1bOB" } else { "\x1b[B" }),
        Key::ArrowRight => Some(if appCursor { "\x1bOC" } else { "\x1b[C" }),
        Key::ArrowLeft => Some(if appCursor { "\x1bOD" } else { "\x1b[D" }),
        Key::Home => Some("\x1b[H"),
        Key::End => Some("\x1b[F"),
        Key::Delete => Some("\x1b[3~"),
        Key::PageUp => {
            state.scrollBy(viewRows.max(1) as i32, viewRows, events);
            None
        }
        Key::PageDown => {
            state.scrollBy(-(viewRows.max(1) as i32), viewRows, events);
            None
        }
        _ => None,
    };
    if let Some(s) = seq {
        state.resetScrollToBottom();
        events.rawInput.push(s.to_string());
    }
}

fn resolveAnsiColor(color: AnsiColor, defaultCol: Color32, bold: bool, dark: bool) -> Color32 {
    match color {
        AnsiColor::Spec(rgb) => ansiSpecColor(rgb.r, rgb.g, rgb.b),
        AnsiColor::Indexed(idx) => ansiIndexedColor(idx, bold, dark),
        AnsiColor::Named(named) => match named {
            NamedColor::Foreground | NamedColor::BrightForeground | NamedColor::DimForeground => {
                defaultCol
            }
            NamedColor::Background => Color32::TRANSPARENT,
            NamedColor::Black | NamedColor::DimBlack => ansiPalette16(0, bold, dark),
            NamedColor::Red | NamedColor::DimRed => ansiPalette16(1, bold, dark),
            NamedColor::Green | NamedColor::DimGreen => ansiPalette16(2, bold, dark),
            NamedColor::Yellow | NamedColor::DimYellow => ansiPalette16(3, bold, dark),
            NamedColor::Blue | NamedColor::DimBlue => ansiPalette16(4, bold, dark),
            NamedColor::Magenta | NamedColor::DimMagenta => ansiPalette16(5, bold, dark),
            NamedColor::Cyan | NamedColor::DimCyan => ansiPalette16(6, bold, dark),
            NamedColor::White | NamedColor::DimWhite => ansiPalette16(7, bold, dark),
            NamedColor::BrightBlack => ansiPalette16(0, true, dark),
            NamedColor::BrightRed => ansiPalette16(1, true, dark),
            NamedColor::BrightGreen => ansiPalette16(2, true, dark),
            NamedColor::BrightYellow => ansiPalette16(3, true, dark),
            NamedColor::BrightBlue => ansiPalette16(4, true, dark),
            NamedColor::BrightMagenta => ansiPalette16(5, true, dark),
            NamedColor::BrightCyan => ansiPalette16(6, true, dark),
            NamedColor::BrightWhite => ansiPalette16(7, true, dark),
            NamedColor::Cursor => defaultCol,
        },
    }
}

fn renderInputBar(
    ui: &mut Ui,
    tokens: Tokens,
    state: &mut WslConsoleState,
    inPopout: bool,
    wslConnected: bool,
    events: &mut WslConsoleEvents,
) {
    let dotCol = if wslConnected { tokens.ok } else { tokens.warn };
    let (userHost, fullCwd) = state.promptParts();
    let compactCwd = compactCwdBadge(&fullCwd);
    let hoverTip = if wslConnected {
        let distro = state.wslDistroName.as_deref().unwrap_or("WSL");
        format!("{userHost}:{fullCwd}\n{distro}")
    } else {
        format!("{userHost}:{fullCwd}\nOffline")
    };
    let mut dragOffset = state.dragOffset;
    let mut hideReq = false;

    uiKit::splitRow(
        ui,
        UiDensity::Inline,
        |ui, m| {
            if !inPopout {
                uiKit::dragGrip(
                    ui,
                    tokens,
                    m,
                    &mut dragOffset,
                    "Drag to move Console (double-click to reset)",
                );
                if uiKit::iconBtn(
                    ui,
                    tokens,
                    m,
                    SvgIcon::X,
                    false,
                    Some(tokens.textPrimary),
                    "Hide Console (F2 to restore)",
                )
                .clicked()
                {
                    hideReq = true;
                }
            }

            uiKit::statusBadge(
                ui,
                tokens,
                m,
                Some(SvgIcon::Terminal),
                dotCol,
                &compactCwd,
                true,
                &hoverTip,
            );
        },
        |ui, m| {
            if !inPopout {
                let expIco = if state.expanded {
                    SvgIcon::ChevronDown
                } else {
                    SvgIcon::ChevronsUp
                };
                if uiKit::iconBtn(
                    ui,
                    tokens,
                    m,
                    expIco,
                    state.expanded,
                    None,
                    "Expand / Collapse Console (F2)",
                )
                .clicked()
                {
                    state.expanded = !state.expanded;
                }
                if uiKit::iconBtn(
                    ui,
                    tokens,
                    m,
                    SvgIcon::ExternalLink,
                    false,
                    None,
                    "Pop out to independent OS window",
                )
                .clicked()
                {
                    state.poppedOut = true;
                }
            } else if uiKit::pillBtn(ui, tokens, m, "Send", None, Some(tokens.accent), "").clicked()
            {
                let cmd = state.input.trim().to_string();
                state.input.clear();
                if !cmd.is_empty() {
                    state.recordHistory(&cmd);
                    state.resetScrollToBottom();
                    events.submittedCmd = Some(cmd);
                }
            }

            let fillW = ui.available_width().max(15.0 * m.x);
            let resp = ui
                .push_id(
                    if inPopout { "ffWslInPop" } else { "ffWslInDock" },
                    |ui| {
                        uiKit::textInput(
                            ui,
                            tokens,
                            m,
                            &mut state.input,
                            fillW,
                            "WSL / OpenFOAM command (ls, blockMesh, checkMesh, simpleFoam)...",
                        )
                    },
                )
                .inner;

            if resp.has_focus() {
                if ui.input(|i| i.key_pressed(Key::ArrowUp)) && !state.cmdHistory.is_empty() {
                    let next = match state.historyCursor {
                        None => state.cmdHistory.len() - 1,
                        Some(idx) => idx.saturating_sub(1),
                    };
                    state.historyCursor = Some(next);
                    state.input = state.cmdHistory[next].clone();
                } else if ui.input(|i| i.key_pressed(Key::ArrowDown))
                    && let Some(idx) = state.historyCursor
                {
                    if idx + 1 < state.cmdHistory.len() {
                        let next = idx + 1;
                        state.historyCursor = Some(next);
                        state.input = state.cmdHistory[next].clone();
                    } else {
                        state.historyCursor = None;
                        state.input.clear();
                    }
                }
            }

            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let cmd = state.input.trim().to_string();
                state.input.clear();
                if !cmd.is_empty() {
                    state.recordHistory(&cmd);
                    state.resetScrollToBottom();
                    events.submittedCmd = Some(cmd);
                }
                resp.request_focus();
            }
        },
    );
    state.dragOffset = dragOffset;
    if hideReq {
        events.hideRequested = true;
    }
}

fn compactCwdBadge(cwd: &str) -> String {
    const MAX: usize = 24;
    if cwd.len() <= MAX {
        return cwd.to_string();
    }
    if let Some(pos) = cwd.rfind('/') {
        let tail = &cwd[pos..];
        if tail.len() + 3 <= MAX {
            return format!("...{tail}");
        }
    }
    let keep = cwd.len().saturating_sub(MAX.saturating_sub(3));
    format!("...{}", &cwd[keep..])
}
