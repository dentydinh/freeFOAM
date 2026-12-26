use crate::ui::dialogs::DialogOutcome;
use crate::ui::svgIcons::{SvgIcon, paintSvg};
use crate::ui::theme::{Tokens, WorkspaceTab, alphaLevel, withAlpha};
use crate::ui::uiKit::{self, ChipTone, UiDensity, UiMetrics};
use egui::{
    Align2, Color32, CornerRadius, Id, Key, Order, Rect, RichText, Sense, Stroke, Ui, pos2,
    scroll_area::ScrollBarVisibility, vec2,
};
use freeFOAMProtocol::caseArchive::RemoteCaseEntry;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

const LARGE_VIRTUAL_VIEW_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseNodeKind {
    CaseRoot,
    TimeDir,
    ConstantDir,
    SystemDir,
    Directory,
    DictFile,
    ScriptFile,
    CadMeshFile,
    MediaFile,
    LogFile,
    FoamMarker,
    File,
}

impl CaseNodeKind {
    pub fn isDir(self) -> bool {
        matches!(
            self,
            Self::CaseRoot
                | Self::TimeDir
                | Self::ConstantDir
                | Self::SystemDir
                | Self::Directory
        )
    }

    pub fn isTextEditable(self) -> bool {
        matches!(
            self,
            Self::DictFile | Self::ScriptFile | Self::LogFile | Self::FoamMarker | Self::File
        )
    }

    fn svgIcon(self) -> SvgIcon {
        match self {
            Self::CaseRoot => SvgIcon::FolderOpen,
            Self::TimeDir => SvgIcon::Clock,
            Self::ConstantDir => SvgIcon::Database,
            Self::SystemDir => SvgIcon::Cog,
            Self::Directory => SvgIcon::Folder,
            Self::DictFile => SvgIcon::FileCode,
            Self::ScriptFile => SvgIcon::Terminal,
            Self::CadMeshFile => SvgIcon::Box,
            Self::MediaFile => SvgIcon::Camera,
            Self::LogFile => SvgIcon::FileText,
            Self::FoamMarker => SvgIcon::Diamond,
            Self::File => SvgIcon::File,
        }
    }

    fn iconColor(self, tokens: Tokens) -> Color32 {
        match self {
            Self::CaseRoot | Self::FoamMarker => tokens.warn,
            Self::TimeDir => WorkspaceTab::File.accent(tokens.dark),
            Self::ConstantDir => WorkspaceTab::Mesh.accent(tokens.dark),
            Self::SystemDir => WorkspaceTab::Geometry.accent(tokens.dark),
            Self::Directory => tokens.textMuted,
            Self::DictFile => WorkspaceTab::Geometry.accent(tokens.dark),
            Self::ScriptFile => tokens.ok,
            Self::CadMeshFile => WorkspaceTab::Simulation.accent(tokens.dark),
            Self::MediaFile => tokens.accent,
            Self::LogFile => WorkspaceTab::Mesh.accent(tokens.dark),
            Self::File => tokens.textMuted,
        }
    }
}

#[derive(Debug, Clone)]
struct CaseNode {
    name: String,
    path: PathBuf,
    kind: CaseNodeKind,
    sizeBytes: u64,
    children: Vec<CaseNode>,
    childrenLoaded: bool,
}

#[derive(Debug, Clone)]
enum FileModal {
    NewFile { parent: PathBuf, name: String, err: String },
    NewFolder { parent: PathBuf, name: String, err: String },
    Rename { target: PathBuf, name: String, err: String },
    Delete { targets: Vec<PathBuf> },
    CleanCase { caseDir: PathBuf },
}

#[derive(Debug, Clone)]
struct OpenDictEditor {
    path: PathBuf,
    content: String,
    foldedBlocks: Vec<(String, String)>,
    largeLines: Option<Vec<String>>,
    rawByteLen: usize,
    dirty: bool,
    status: String,
}

fn foldNonUniformLists(raw: &str) -> (String, Vec<(String, String)>) {
    let bytes = raw.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n.min(256 * 1024));
    let mut blocks: Vec<(String, String)> = Vec::new();
    let mut cursor = 0usize;
    while cursor < n {
        let Some(rel) = raw[cursor..].find("nonuniform") else {
            out.push_str(&raw[cursor..]);
            break;
        };
        let pos = cursor + rel;
        let prevOk = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric();
        let afterKw = pos + "nonuniform".len();
        let nextOk = afterKw < n && bytes[afterKw].is_ascii_whitespace();
        if !prevOk || !nextOk {
            out.push_str(&raw[cursor..afterKw]);
            cursor = afterKw;
            continue;
        }
        let Some(openRel) = raw[afterKw..].find('(') else {
            out.push_str(&raw[cursor..]);
            break;
        };
        let openPos = afterKw + openRel;
        let between = &raw[afterKw..openPos];
        if between.len() > 160 || between.contains(';') || between.contains('{') {
            out.push_str(&raw[cursor..afterKw]);
            cursor = afterKw;
            continue;
        }
        let mut depth = 0i32;
        let mut i = openPos;
        let mut closePos = None;
        while i < n {
            let b = bytes[i];
            if b == b'(' {
                depth += 1;
            } else if b == b')' {
                depth -= 1;
                if depth == 0 {
                    closePos = Some(i);
                    break;
                }
            }
            i += 1;
        }
        let Some(endParen) = closePos else {
            out.push_str(&raw[cursor..]);
            break;
        };
        let blockLen = endParen + 1 - openPos;
        if blockLen < 2048 {
            out.push_str(&raw[cursor..endParen + 1]);
            cursor = endParen + 1;
            continue;
        }
        out.push_str(&raw[cursor..openPos]);
        let countToken = between
            .split_whitespace()
            .rev()
            .find(|tok| tok.bytes().all(|c| c.is_ascii_digit()))
            .unwrap_or("?");
        let idx = blocks.len();
        let marker = format!(
            "/* __FF_NONUNIFORM_{idx}__ ({countToken} entries, {:.2} MB — preserved verbatim on Save) */",
            blockLen as f64 / (1024.0 * 1024.0)
        );
        blocks.push((marker.clone(), raw[openPos..=endParen].to_string()));
        out.push_str(&marker);
        cursor = endParen + 1;
    }
    (out, blocks)
}

fn unfoldNonUniformLists(content: &str, blocks: &[(String, String)]) -> String {
    if blocks.is_empty() {
        return content.to_string();
    }
    let mut out = content.to_string();
    for (marker, orig) in blocks {
        if let Some(idx) = out.find(marker.as_str()) {
            out.replace_range(idx..idx + marker.len(), orig);
        }
    }
    out
}

fn buildDictEditorFromBytes(path: &Path, bytes: &[u8]) -> OpenDictEditor {
    let rawByteLen = bytes.len();
    let decoded = String::from_utf8_lossy(bytes);
    let normalized = if decoded.contains("\r\n") {
        decoded.replace("\r\n", "\n")
    } else {
        decoded.into_owned()
    };
    let (folded, foldedBlocks) = foldNonUniformLists(&normalized);
    if folded.len() > LARGE_VIRTUAL_VIEW_BYTES {
        let lines: Vec<String> = folded.lines().map(str::to_string).collect();
        let lineCount = lines.len();
        OpenDictEditor {
            path: path.to_path_buf(),
            content: String::new(),
            foldedBlocks: Vec::new(),
            largeLines: Some(lines),
            rawByteLen,
            dirty: false,
            status: format!(
                "Loaded virtual view ({lineCount} lines · {:.1} MB · Read-only)",
                rawByteLen as f64 / (1024.0 * 1024.0)
            ),
        }
    } else {
        let lines = folded.lines().count();
        let status = if foldedBlocks.is_empty() {
            format!("Loaded ({lines} lines · LF)")
        } else {
            format!(
                "Loaded ({lines} lines · {} nonuniform folded · {:.1} MB · LF)",
                foldedBlocks.len(),
                rawByteLen as f64 / (1024.0 * 1024.0)
            )
        };
        OpenDictEditor {
            path: path.to_path_buf(),
            content: folded,
            foldedBlocks,
            largeLines: None,
            rawByteLen,
            dirty: false,
            status,
        }
    }
}

#[derive(Debug, Clone)]
pub enum CaseBrowserAction {
    OpenCaseDialog,
    NewCaseDialog,
    LoadFilesIntoViewport(Vec<PathBuf>),
    LoadPolyMeshSkin(PathBuf),
    RunOpenFoamCommand { label: String, command: String, caseDir: PathBuf },
    OpenInTerminal(PathBuf),
    CaseDiskChanged,
    RefreshRemoteTree(String),
    ReadRemoteFile { caseDir: String, relPath: String },
    WriteRemoteFile { caseDir: String, relPath: String, content: String },
    CaseFileOp { caseDir: String, opKind: String, relPath: String, destRelPath: String },
    Log(String),
}

struct LocalScanResult {
    scanGen: u64,
    rootPath: PathBuf,
    targetDir: PathBuf,
    entries: Vec<CaseNode>,
    dirSignature: Option<u64>,
}

struct FlatCaseRow {
    path: PathBuf,
    name: String,
    kind: CaseNodeKind,
    sizeBytes: u64,
    ancestorsContinue: Vec<bool>,
    isLast: bool,
    isDir: bool,
    isExpanded: bool,
}

struct TempTreeNode {
    node: CaseNode,
    childMap: HashMap<String, usize>,
    children: Vec<TempTreeNode>,
}

pub struct CaseBrowserState {
    rootPath: Option<PathBuf>,
    rootNode: Option<CaseNode>,
    remoteMode: bool,
    expanded: BTreeSet<PathBuf>,
    selected: BTreeSet<PathBuf>,
    primarySelected: Option<PathBuf>,
    anchorPath: Option<PathBuf>,
    filter: String,
    showFilter: bool,
    scrollY: f32,
    contentH: f32,
    dirSignature: u64,
    modal: Option<FileModal>,
    editor: Option<OpenDictEditor>,
    pendingActions: Vec<CaseBrowserAction>,
    localScanTx: mpsc::Sender<LocalScanResult>,
    localScanRx: mpsc::Receiver<LocalScanResult>,
    localScanInFlight: usize,
    scanGen: u64,
    flatRows: Vec<FlatCaseRow>,
    flatDirty: bool,
    lastFilterKey: String,
}

impl Default for CaseBrowserState {
    fn default() -> Self {
        let (localScanTx, localScanRx) = mpsc::channel();
        Self {
            rootPath: None,
            rootNode: None,
            remoteMode: false,
            expanded: BTreeSet::new(),
            selected: BTreeSet::new(),
            primarySelected: None,
            anchorPath: None,
            filter: String::new(),
            showFilter: false,
            scrollY: 0.0,
            contentH: 0.0,
            dirSignature: 0,
            modal: None,
            editor: None,
            pendingActions: Vec::new(),
            localScanTx,
            localScanRx,
            localScanInFlight: 0,
            scanGen: 0,
            flatRows: Vec::new(),
            flatDirty: true,
            lastFilterKey: String::new(),
        }
    }
}

impl CaseBrowserState {
    pub fn syncCaseDir(&mut self, activeCase: Option<&str>, remoteMode: bool) {
        let next = activeCase.map(PathBuf::from);
        if self.rootPath != next || self.remoteMode != remoteMode {
            self.rootPath = next.clone();
            self.remoteMode = remoteMode;
            self.selected.clear();
            self.primarySelected = None;
            self.anchorPath = None;
            self.expanded.clear();
            self.scrollY = 0.0;
            self.scanGen = self.scanGen.wrapping_add(1);
            self.flatDirty = true;
            if let Some(ref p) = next {
                self.expanded.insert(p.clone());
            }
            self.refresh();
        }
    }

    pub fn applyRemoteTree(&mut self, caseDir: &str, entries: &[RemoteCaseEntry]) {
        let root = PathBuf::from(caseDir);
        self.scanGen = self.scanGen.wrapping_add(1);
        if self.rootPath.as_ref() != Some(&root) {
            self.rootPath = Some(root.clone());
            self.expanded.insert(root.clone());
            self.dirSignature = 0;
        }
        let mut tempRoot = TempTreeNode {
            node: CaseNode {
                childrenLoaded: true,
                ..buildCaseRoot(&root)
            },
            childMap: HashMap::new(),
            children: Vec::new(),
        };
        let mut sig: u64 = 14695981039346656037;
        for e in entries {
            let norm = e.relPath.replace('\\', "/");
            let segs: Vec<&str> = norm.split('/').filter(|s| !s.is_empty()).collect();
            if segs.is_empty() {
                continue;
            }
            let top = segs[0];
            let isSetupDict = !e.isDir
                && matches!(top, "system" | "0" | "constant")
                && !(top == "constant"
                    && segs.get(1).is_some_and(|s| *s == "polyMesh" || *s == "triSurface"))
                && !norm.ends_with(".log")
                && !segs.last().is_some_and(|f| f.starts_with("log."));
            if isSetupDict {
                for &b in norm.as_bytes() {
                    sig ^= b as u64;
                    sig = sig.wrapping_mul(1099511628211);
                }
                sig ^= e.bytes;
                sig = sig.wrapping_mul(1099511628211);
            }
            insertTempTreeEntry(&mut tempRoot, &root, &segs, e.isDir, e.bytes);
        }
        let rootNode = finalizeTempTree(tempRoot);
        self.rootNode = Some(rootNode);
        self.flatDirty = true;
        let changed = self.dirSignature != 0 && sig != self.dirSignature;
        self.dirSignature = sig;
        if changed {
            self.pendingActions.push(CaseBrowserAction::CaseDiskChanged);
        }
    }

    pub fn applyRemoteFileContent(&mut self, caseDir: &str, relPath: &str, content: &str) {
        let full = PathBuf::from(caseDir).join(relPath);
        let mut ed = buildDictEditorFromBytes(&full, content.as_bytes());
        if self.remoteMode {
            ed.status = format!("Remote · {}", ed.status);
        }
        self.editor = Some(ed);
    }

    pub fn markRemoteFileSaved(&mut self, caseDir: &str, relPath: &str, bytesWritten: u64) {
        let full = PathBuf::from(caseDir).join(relPath);
        if let Some(ref mut ed) = self.editor
            && ed.path == full
        {
            ed.dirty = false;
            ed.rawByteLen = bytesWritten as usize;
            ed.status = if self.remoteMode {
                format!("Saved to remote ({bytesWritten} B · LF)")
            } else {
                format!("Saved ({bytesWritten} B · LF)")
            };
        }
    }

    pub fn rootChildCount(&self) -> usize {
        self.rootNode.as_ref().map(|r| r.children.len()).unwrap_or(0)
    }

    fn spawnLocalScan(&mut self, targetDir: PathBuf, computeSig: bool) {
        let Some(ref root) = self.rootPath else {
            return;
        };
        if self.remoteMode || !targetDir.is_dir() {
            return;
        }
        let scanGen = self.scanGen;
        let rootClone = root.clone();
        let tx = self.localScanTx.clone();
        self.localScanInFlight = self.localScanInFlight.saturating_add(1);
        std::thread::spawn(move || {
            let res = scanLocalDirShallow(scanGen, rootClone, targetDir, computeSig);
            let _ = tx.send(res);
        });
    }

    pub fn pollLocalScan(&mut self, ctx: &egui::Context) {
        let mut received = false;
        while let Ok(res) = self.localScanRx.try_recv() {
            self.localScanInFlight = self.localScanInFlight.saturating_sub(1);
            if res.scanGen != self.scanGen || self.rootPath.as_ref() != Some(&res.rootPath) {
                continue;
            }
            received = true;
            if res.targetDir == res.rootPath {
                let mut nextRoot = self
                    .rootNode
                    .take()
                    .unwrap_or_else(|| buildCaseRoot(&res.rootPath));
                mergeScannedChildren(&mut nextRoot, res.entries);
                nextRoot.childrenLoaded = true;
                self.rootNode = Some(nextRoot);
                if let Some(sig) = res.dirSignature {
                    let changed = self.dirSignature != 0 && sig != self.dirSignature;
                    self.dirSignature = sig;
                    if changed {
                        self.pendingActions.push(CaseBrowserAction::CaseDiskChanged);
                    }
                }
            } else if let Some(ref mut rootNode) = self.rootNode
                && let Some(target) = findNodeMut(rootNode, &res.targetDir)
            {
                mergeScannedChildren(target, res.entries);
                target.childrenLoaded = true;
            }
            self.flatDirty = true;
        }
        if received {
            ctx.request_repaint();
        } else if self.localScanInFlight > 0 {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    pub fn refresh(&mut self) {
        let Some(root) = self.rootPath.clone() else {
            self.rootNode = None;
            self.dirSignature = 0;
            self.flatRows.clear();
            self.flatDirty = false;
            return;
        };
        if !self.remoteMode {
            if root.is_dir() {
                self.spawnLocalScan(root.clone(), true);
                for dir in self.expanded.clone() {
                    if dir != root && dir.is_dir() {
                        self.spawnLocalScan(dir, false);
                    }
                }
            }
        } else {
            self.pendingActions.push(CaseBrowserAction::RefreshRemoteTree(
                root.to_string_lossy().into_owned(),
            ));
        }
    }

    pub fn openFileInEditor(&mut self, path: &Path) {
        if let Some(ref root) = self.rootPath {
            let rel = relPathFromRoot(root, path);
            self.pendingActions.push(CaseBrowserAction::ReadRemoteFile {
                caseDir: root.to_string_lossy().into_owned(),
                relPath: rel,
            });
        }
    }

    pub fn forceRefresh(&mut self) {
        self.refresh();
    }

    pub fn takeActions(&mut self) -> Vec<CaseBrowserAction> {
        std::mem::take(&mut self.pendingActions)
    }

    fn collapseAll(&mut self) {
        self.expanded.clear();
        if let Some(ref root) = self.rootPath {
            self.expanded.insert(root.clone());
        }
        self.scrollY = 0.0;
        self.flatDirty = true;
    }

    fn expandAllUnder(&mut self, dir: &Path) {
        fn walkNodes(node: &CaseNode, target: &Path, under: bool, expanded: &mut BTreeSet<PathBuf>, unloaded: &mut Vec<PathBuf>, depth: usize) {
            if depth > 8 {
                return;
            }
            let active = under || node.path == target;
            if active && node.kind.isDir() {
                expanded.insert(node.path.clone());
                if !node.childrenLoaded {
                    unloaded.push(node.path.clone());
                }
            }
            for ch in &node.children {
                walkNodes(ch, target, active, expanded, unloaded, depth + 1);
            }
        }
        let mut unloaded = Vec::new();
        if let Some(ref root) = self.rootNode {
            walkNodes(root, dir, false, &mut self.expanded, &mut unloaded, 0);
        }
        if !self.remoteMode {
            for u in unloaded {
                self.spawnLocalScan(u, false);
            }
        }
        self.flatDirty = true;
    }

    fn ensureFlatRows(&mut self, filterLc: &str) {
        if !self.flatDirty && self.lastFilterKey == filterLc {
            return;
        }
        self.flatRows.clear();
        self.lastFilterKey.clear();
        self.lastFilterKey.push_str(filterLc);
        self.flatDirty = false;
        let Some(ref root) = self.rootNode else {
            return;
        };
        let mut ancestors = Vec::with_capacity(8);
        if filterLc.is_empty() {
            let n = root.children.len();
            for (idx, child) in root.children.iter().enumerate() {
                collectFlatRowsNoFilter(child, &mut ancestors, idx + 1 == n, &self.expanded, &mut self.flatRows);
            }
        } else {
            let mut matchCache: HashMap<PathBuf, bool> = HashMap::new();
            computeFilterMatches(root, filterLc, &mut matchCache);
            let visChildren: Vec<&CaseNode> = root
                .children
                .iter()
                .filter(|c| matchCache.get(&c.path).copied().unwrap_or(false))
                .collect();
            let n = visChildren.len();
            for (idx, child) in visChildren.into_iter().enumerate() {
                collectFlatRowsFiltered(child, &mut ancestors, idx + 1 == n, &matchCache, &mut self.flatRows);
            }
        }
    }
}

pub fn showFloatingCaseBrowser(
    ctx: &egui::Context,
    viewportRect: Rect,
    tokens: Tokens,
    visible: &mut bool,
    state: &mut CaseBrowserState,
    anchorRect: Option<Rect>,
) -> Vec<CaseBrowserAction> {
    state.pollLocalScan(ctx);

    if *visible {
        if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::F5)) {
            state.refresh();
        }
        if ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(Key::F)) {
            state.showFilter = true;
        }
        if state.modal.is_none() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            if state.showFilter {
                state.showFilter = false;
                state.filter.clear();
            } else {
                *visible = false;
            }
        }
    }

    if *visible {
        let m = UiMetrics::forCtx(ctx, UiDensity::Inline);
        let x = m.x;
        let activeW = (viewportRect.width() * 0.22)
            .clamp(52.0 * x, 76.0 * x)
            .min((viewportRect.width() - 8.0 * x).max(40.0 * x));
        let maxListH = (viewportRect.height() * 0.54).clamp(44.0 * x, 118.0 * x);
        let minAnchorX = (viewportRect.left() + activeW + 2.0 * x).min(viewportRect.right() - 2.0 * x);
        let anchorX = anchorRect
            .map(|r| r.right())
            .unwrap_or(viewportRect.right() - 2.0 * x)
            .clamp(minAnchorX, viewportRect.right() - 2.0 * x);
        let anchorY = viewportRect.bottom() - 2.0 * x;

        egui::Area::new(Id::unique("ff_floating_case_browser"))
            .order(Order::Middle)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(pos2(anchorX, anchorY))
            .show(ctx, |ui| {
                uiKit::floatingPanel(ui, tokens, m, activeW, None, 11, |ui| {
                    drawCaseBrowserContents(ui, tokens, state, visible, maxListH);
                });
            });
    }

    showFileModals(ctx, tokens, state);
    showDictEditorWindow(ctx, tokens, state);

    state.takeActions()
}

fn drawCaseBrowserHeaderBar(ui: &mut Ui, tokens: Tokens, state: &mut CaseBrowserState, visible: &mut bool) {
    let m = UiMetrics::forUi(ui, UiDensity::Inline);
    let x = m.x;
    let hasCase = state.rootPath.is_some();
    let title = state
        .rootPath
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Case Folder");
    let countText = state
        .rootNode
        .as_ref()
        .filter(|r| !r.children.is_empty())
        .map(|r| format!("{}", r.children.len()));

    let mut doRefresh = false;
    let mut doToggleFilter = false;
    let mut doClose = false;

    let barHit = uiKit::row(ui, UiDensity::Inline, |ui, m| {
        ui.spacing_mut().item_spacing.x = 1.25 * x;
        let iconSz = m.iconS;
        let (iconR, iconResp) = ui.allocate_exact_size(vec2(iconSz, m.ctrlH), Sense::click());
        paintSvg(
            ui.painter(),
            Rect::from_center_size(iconR.center(), vec2(iconSz, iconSz)),
            SvgIcon::FolderOpen,
            if hasCase { tokens.warn } else { tokens.textMuted },
        );
        let titleCol = if hasCase { tokens.textPrimary } else { tokens.textMuted };
        let countPillW = countText
            .as_ref()
            .map(|t| {
                ui.painter()
                    .layout_no_wrap(t.clone(), m.font(), tokens.textMuted)
                    .size()
                    .x
                    + 4.5 * x
            })
            .unwrap_or(0.0);
        let rightBtnsW = m.ctrlH * 3.0 + 3.75 * x;
        let rightReserve = rightBtnsW + countPillW + 2.5 * x;
        let titleAvailW = (ui.available_width() - rightReserve).max(8.0 * x);
        let titleResp = uiKit::marqueeLabel(ui, tokens, m, title, titleCol, true, titleAvailW, true);
        let mut hit = iconResp.union(titleResp);
        if let Some(ref countStr) = countText {
            hit = hit.union(uiKit::chip(ui, tokens, m, countStr, ChipTone::Muted));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.75 * x;
            if uiKit::iconBtn(ui, tokens, m, SvgIcon::X, false, None, "").clicked() {
                doClose = true;
            }
            if uiKit::iconBtn(ui, tokens, m, SvgIcon::Search, state.showFilter, Some(tokens.accent), "").clicked() {
                doToggleFilter = true;
            }
            if uiKit::iconBtn(ui, tokens, m, SvgIcon::RefreshCw, false, None, "").clicked() {
                doRefresh = true;
            }
        });
        hit
    });

    if doRefresh {
        state.refresh();
    }
    if doToggleFilter {
        state.showFilter = !state.showFilter;
        if !state.showFilter {
            state.filter.clear();
        }
    }
    if doClose {
        *visible = false;
    }

    if barHit.clicked() && !hasCase {
        state.pendingActions.push(CaseBrowserAction::OpenCaseDialog);
    }

    let rootDirOpt = state.rootPath.clone();
    let remoteMode = state.remoteMode;
    uiKit::contextMenu(&barHit, tokens, |ui, cm| {
        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
            uiKit::rowLabel(ui, tokens, rm, "CASE FOLDER", tokens.warn, true, false, false);
        });
        ui.separator();
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::Search),
                shortcut: "Ctrl+F",
                ..uiKit::MenuItem::new("Search / Filter Files")
            },
        ) {
            state.showFilter = !state.showFilter;
            if !state.showFilter {
                state.filter.clear();
            }
        }
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::RefreshCw),
                shortcut: "F5",
                ..uiKit::MenuItem::new("Refresh Tree")
            },
        ) {
            state.refresh();
        }
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::ChevronsUp),
                ..uiKit::MenuItem::new("Collapse All Folders")
            },
        ) {
            state.collapseAll();
        }
        ui.separator();
        if !remoteMode
            && let Some(ref dir) = rootDirOpt
            && uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::ExternalLink),
                    ..uiKit::MenuItem::new("Open in File Explorer")
                },
            )
        {
            revealInExplorer(dir);
        }
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::FolderOpen),
                ..uiKit::MenuItem::new("Open Another Case...")
            },
        ) {
            state.pendingActions.push(CaseBrowserAction::OpenCaseDialog);
        }
    });
}

fn drawCaseBrowserContents(
    ui: &mut Ui,
    tokens: Tokens,
    state: &mut CaseBrowserState,
    visible: &mut bool,
    listH: f32,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Inline);
    let x = m.x;

    drawCaseBrowserHeaderBar(ui, tokens, state, visible);
    ui.add_space(0.75 * x);
    let divRect = ui.available_rect_before_wrap();
    ui.painter().line_segment(
        [divRect.left_top(), pos2(divRect.right(), divRect.top())],
        Stroke::new(1.0, withAlpha(tokens.border, 7)),
    );
    ui.add_space(0.75 * x);

    if state.showFilter {
        uiKit::row(ui, UiDensity::Inline, |ui, fm| {
            let clearW = fm.ctrlH + fm.gapX;
            let w = (ui.available_width() - clearW).max(fm.x * 16.0);
            uiKit::textInput(ui, tokens, fm, &mut state.filter, w, "Filter dicts, STL, logs...");
            if uiKit::iconBtn(ui, tokens, fm, SvgIcon::X, false, None, "Close filter (Esc)").clicked() {
                state.filter.clear();
                state.showFilter = false;
            }
        });
        ui.add_space(m.gapY * 0.5);
    }

    let mut needRefresh = false;
    let mut toggleExpand: Option<PathBuf> = None;
    let mut openEditorPath: Option<PathBuf> = None;
    let mut clickSelect: Option<(PathBuf, bool, bool)> = None;
    let mut ctxAction: Option<PendingNodeAction> = None;

    let filterLc = state.filter.trim().to_ascii_lowercase();
    let rootPathClone = state.rootPath.clone();
    let remoteMode = state.remoteMode;
    let hasRootNode = state.rootNode.is_some();

    if !hasRootNode {
        ui.add_space(1.5 * x);
        ui.label(
            RichText::new("No OpenFOAM case loaded")
                .size(m.fontSz)
                .color(tokens.textMuted),
        );
        ui.add_space(1.5 * x);
        uiKit::row(ui, UiDensity::Inline, |ui, m| {
            if uiKit::pillBtn(
                ui,
                tokens,
                m,
                "Open Case...",
                None,
                Some(tokens.accent),
                "",
            )
            .clicked()
            {
                state.pendingActions.push(CaseBrowserAction::OpenCaseDialog);
            }
            if uiKit::pillBtn(ui, tokens, m, "New Case", None, None, "").clicked() {
                state.pendingActions.push(CaseBrowserAction::NewCaseDialog);
            }
        });
        return;
    }

    state.ensureFlatRows(&filterLc);
    let rowCount = state.flatRows.len();
    let rowH = m.rowH;

    if rowCount == 0 {
        ui.add_space(1.5 * x);
        ui.label(
            RichText::new(if filterLc.is_empty() {
                "(empty case folder)"
            } else {
                "No matching entries"
            })
            .size(m.fontSz)
            .color(tokens.textMuted),
        );
    } else {
        let out = egui::ScrollArea::vertical()
            .id_salt("ff_case_browser_scroll")
            .max_height(listH)
            .auto_shrink([false, true])
            .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
            .vertical_scroll_offset(state.scrollY)
            .show_rows(ui, rowH, rowCount, |ui, rowRange| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if let Some(ref root) = state.rootNode {
                    for row in &state.flatRows[rowRange] {
                        renderFlatCaseRow(
                            ui,
                            tokens,
                            row,
                            root,
                            rootPathClone.as_deref(),
                            remoteMode,
                            &state.selected,
                            &mut toggleExpand,
                            &mut openEditorPath,
                            &mut clickSelect,
                            &mut ctxAction,
                        );
                    }
                }
            });
        state.scrollY = out.state.clamped_offset().y;
        state.contentH = out.content_size.y;
    }

    if let Some(ref root) = state.rootNode
        && let Some(ref rootDir) = rootPathClone
    {
        let tailH = 2.0 * x;
        let emptyResp = ui.allocate_response(vec2(ui.available_width(), tailH), Sense::click());
        uiKit::contextMenu(&emptyResp, tokens, |ui, cm| {
            drawNodeContextMenu(ui, tokens, cm, root, rootDir, remoteMode, &state.selected, &mut ctxAction);
        });
    }

    if !ui.ctx().egui_wants_keyboard_input()
        && let Some(ref sel) = state.primarySelected.clone()
        && state.rootPath.as_ref() != Some(sel)
        && ui.input(|i| i.key_pressed(Key::Delete))
        && ui.rect_contains_pointer(ui.max_rect())
    {
        let targets = if state.selected.len() > 1 && state.selected.contains(sel) {
            state.selected.iter().cloned().collect()
        } else {
            vec![sel.clone()]
        };
        state.modal = Some(FileModal::Delete { targets });
    }

    if let Some((path, ctrlDown, shiftDown)) = clickSelect {
        if shiftDown {
            let anchor = state
                .anchorPath
                .clone()
                .or_else(|| state.primarySelected.clone())
                .unwrap_or_else(|| path.clone());
            let posA = state.flatRows.iter().position(|r| r.path == anchor);
            let posB = state.flatRows.iter().position(|r| r.path == path);
            if let (Some(ia), Some(ib)) = (posA, posB) {
                if !ctrlDown {
                    state.selected.clear();
                }
                let (lo, hi) = if ia <= ib { (ia, ib) } else { (ib, ia) };
                for item in &state.flatRows[lo..=hi] {
                    state.selected.insert(item.path.clone());
                }
            } else {
                if !ctrlDown {
                    state.selected.clear();
                }
                state.selected.insert(path.clone());
            }
            if state.anchorPath.is_none() {
                state.anchorPath = Some(anchor);
            }
            state.primarySelected = Some(path);
        } else if ctrlDown {
            if !state.selected.remove(&path) {
                state.selected.insert(path.clone());
            }
            state.anchorPath = Some(path.clone());
            state.primarySelected = Some(path);
        } else {
            state.selected.clear();
            state.selected.insert(path.clone());
            state.anchorPath = Some(path.clone());
            state.primarySelected = Some(path);
        }
    }

    if let Some(dir) = toggleExpand {
        if state.expanded.remove(&dir) {
            state.flatDirty = true;
        } else {
            state.expanded.insert(dir.clone());
            state.flatDirty = true;
            if !state.remoteMode {
                let needsLoad = state
                    .rootNode
                    .as_ref()
                    .and_then(|r| findNode(r, &dir))
                    .is_some_and(|n| !n.childrenLoaded);
                if needsLoad {
                    state.spawnLocalScan(dir, false);
                }
            } else {
                needRefresh = true;
            }
        }
    }

    if let Some(p) = openEditorPath {
        state.openFileInEditor(&p);
    }

    if let Some(act) = ctxAction {
        handleNodeAction(ui.ctx(), state, act, &mut needRefresh);
    }

    if needRefresh {
        state.refresh();
    }
}

#[derive(Debug, Clone)]
enum PendingNodeAction {
    OpenEditor(PathBuf),
    OpenOsDefault(PathBuf),
    LoadViewport(Vec<PathBuf>),
    LoadPolyMeshSkin(PathBuf),
    RunFoam { label: String, cmd: String, caseDir: PathBuf },
    CleanCase(PathBuf),
    OpenTerminal(PathBuf),
    RevealExplorer(PathBuf),
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Duplicate(PathBuf),
    Rename(PathBuf),
    Delete(Vec<PathBuf>),
    CopyText { text: String, desc: String },
    ExpandAll(PathBuf),
    CollapseAll,
    Refresh,
}

#[allow(clippy::too_many_arguments)]
fn renderFlatCaseRow(
    ui: &mut Ui,
    tokens: Tokens,
    row: &FlatCaseRow,
    rootNode: &CaseNode,
    caseRoot: Option<&Path>,
    remoteMode: bool,
    selectedSet: &BTreeSet<PathBuf>,
    toggleExpand: &mut Option<PathBuf>,
    openEditorPath: &mut Option<PathBuf>,
    clickSelect: &mut Option<(PathBuf, bool, bool)>,
    ctxAction: &mut Option<PendingNodeAction>,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Inline);
    let x = m.x;
    let isDir = row.isDir;
    let isExpanded = row.isExpanded;
    let isSelected = selectedSet.contains(&row.path);

    let rowH = m.rowH;
    let indentW = (rowH * 0.65).round();
    let chvW = (rowH * 0.52).round();
    let icoSz = (rowH * 0.64).clamp(3.0 * x, 4.0 * x);

    let rowRect = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), rowH));
    let rowHovered = ui.rect_contains_pointer(rowRect);

    let rowBg = if isSelected {
        tokens.accentFill(alphaLevel(if tokens.dark { 3 } else { 2 }))
    } else if rowHovered {
        withAlpha(tokens.hover, if tokens.dark { 8 } else { 9 })
    } else {
        Color32::TRANSPARENT
    };

    if rowBg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rowRect, CornerRadius::same(m.radius), rowBg);
    }

    let showSize = !isDir && row.sizeBytes > 0 && (rowHovered || isSelected);
    let sizeGalley = if showSize {
        Some(ui.painter().layout_no_wrap(
            formatBytesCompact(row.sizeBytes),
            m.font(),
            tokens.textMuted,
        ))
    } else {
        None
    };

    let rowResp = ui
        .scope_builder(
            egui::UiBuilder::new()
                .max_rect(rowRect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 1.25 * x;

                uiKit::drawTreeGuides(ui, tokens, &row.ancestorsContinue, row.isLast, rowH, indentW);

                if isDir {
                    let (chvR, chvResp) =
                        ui.allocate_exact_size(vec2(chvW, rowH), Sense::click());
                    let chvIco = if isExpanded {
                        SvgIcon::ChevronDown
                    } else {
                        SvgIcon::ChevronRight
                    };
                    paintSvg(
                        ui.painter(),
                        Rect::from_center_size(chvR.center(), vec2(chvW - 1.0, chvW - 1.0)),
                        chvIco,
                        tokens.textMuted,
                    );
                    if chvResp.clicked() {
                        *toggleExpand = Some(row.path.clone());
                    }
                } else {
                    ui.add_space(chvW);
                }

                let (icoR, icoResp) =
                    ui.allocate_exact_size(vec2(icoSz, icoSz), Sense::click());
                paintSvg(
                    ui.painter(),
                    icoR,
                    row.kind.svgIcon(),
                    row.kind.iconColor(tokens),
                );

                let labelCol = if isSelected || isDir {
                    tokens.textPrimary
                } else if row.name.starts_with('.') {
                    tokens.textMuted
                } else {
                    withAlpha(tokens.textPrimary, if tokens.dark { 14 } else { 15 })
                };

                let reservedSizeW = sizeGalley.as_ref().map(|g| g.size().x + 2.5 * x).unwrap_or(0.0);
                let labelMaxW = (ui.available_width() - reservedSizeW).max(6.0 * x);
                let lbl = uiKit::marqueeLabel(ui, tokens, m, &row.name, labelCol, false, labelMaxW, true);

                if let Some(galley) = sizeGalley {
                    let pos = pos2(
                        rowRect.right() - x - galley.size().x,
                        rowRect.center().y - galley.size().y * 0.5,
                    );
                    ui.painter().galley(pos, galley, tokens.textMuted);
                }

                let dbl = lbl.double_clicked() || icoResp.double_clicked();
                let clk = lbl.clicked() || icoResp.clicked();
                if dbl {
                    if isDir {
                        *toggleExpand = Some(row.path.clone());
                    } else if row.kind == CaseNodeKind::CadMeshFile {
                        *ctxAction =
                            Some(PendingNodeAction::LoadViewport(vec![row.path.clone()]));
                    } else if row.kind == CaseNodeKind::MediaFile {
                        if !remoteMode {
                            *ctxAction = Some(PendingNodeAction::OpenOsDefault(row.path.clone()));
                        }
                    } else if row.kind.isTextEditable() {
                        *openEditorPath = Some(row.path.clone());
                    }
                } else if clk {
                    let (ctrl, shift) = ui.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift));
                    *clickSelect = Some((row.path.clone(), ctrl, shift));
                }

                lbl.union(icoResp)
            },
        )
        .inner;

    if let Some(rootDir) = caseRoot {
        uiKit::contextMenu(&rowResp, tokens, |ui, cm| {
            if let Some(node) = findNode(rootNode, &row.path) {
                drawNodeContextMenu(ui, tokens, cm, node, rootDir, remoteMode, selectedSet, ctxAction);
            }
        });
    }
}

fn drawNodeContextMenu(
    ui: &mut Ui,
    tokens: Tokens,
    cm: UiMetrics,
    node: &CaseNode,
    caseRoot: &Path,
    remoteMode: bool,
    selectedSet: &BTreeSet<PathBuf>,
    ctxAction: &mut Option<PendingNodeAction>,
) {
    let isDir = node.kind.isDir();
    let isRoot = node.kind == CaseNodeKind::CaseRoot;
    let isTriSurface = node.name.eq_ignore_ascii_case("triSurface") && isDir;
    let isPolyMesh = node.name.eq_ignore_ascii_case("polyMesh") && isDir;

    let selectedCadFiles: Vec<PathBuf> = selectedSet
        .iter()
        .filter(|p| isCadOrMeshFile(p))
        .cloned()
        .collect();

    uiKit::row(ui, UiDensity::Inline, |ui, rm| {
        uiKit::marqueeLabel(ui, tokens, rm, &node.name, tokens.accent, true, rm.ctrlH * 7.5, false);
        if selectedSet.len() > 1 && selectedSet.contains(&node.path) {
            let b = format!("{} items", selectedSet.len());
            uiKit::chip(ui, tokens, rm, &b, uiKit::ChipTone::Muted);
        }
    });
    ui.separator();

    if selectedCadFiles.len() >= 2 && selectedSet.contains(&node.path) {
        let loadSelLbl = format!("Load {} Selected CAD/STL into Viewport", selectedCadFiles.len());
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::Upload),
                ..uiKit::MenuItem::new(&loadSelLbl)
            },
        ) {
            *ctxAction = Some(PendingNodeAction::LoadViewport(selectedCadFiles));
        }
        ui.separator();
    } else if isPolyMesh {
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::GridMesh),
                ..uiKit::MenuItem::new("Load SkinMesh into 3D Viewport")
            },
        ) {
            *ctxAction = Some(PendingNodeAction::LoadPolyMeshSkin(node.path.clone()));
        }
        ui.separator();
    } else if isTriSurface {
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::Upload),
                ..uiKit::MenuItem::new("Load All STLs in triSurface/ to Viewport")
            },
        ) {
            let mut stls: Vec<PathBuf> = node
                .children
                .iter()
                .filter(|c| !c.kind.isDir() && isCadOrMeshFile(&c.path))
                .map(|c| c.path.clone())
                .collect();
            stls.sort();
            if !stls.is_empty() {
                *ctxAction = Some(PendingNodeAction::LoadViewport(stls));
            }
        }
        ui.separator();
    } else if node.kind == CaseNodeKind::CadMeshFile {
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::Upload),
                ..uiKit::MenuItem::new("Load into 3D Viewport")
            },
        ) {
            *ctxAction = Some(PendingNodeAction::LoadViewport(vec![node.path.clone()]));
        }
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::FileCode),
                ..uiKit::MenuItem::new("Open as Text (Editor)")
            },
        ) {
            *ctxAction = Some(PendingNodeAction::OpenEditor(node.path.clone()));
        }
        ui.separator();
    } else if node.kind == CaseNodeKind::MediaFile {
        if !remoteMode {
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::ExternalLink),
                    ..uiKit::MenuItem::new("Open with System App")
                },
            ) {
                *ctxAction = Some(PendingNodeAction::OpenOsDefault(node.path.clone()));
            }
            ui.separator();
        }
    } else if !isDir {
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::FileCode),
                ..uiKit::MenuItem::new("Open in Built-in Editor")
            },
        ) {
            *ctxAction = Some(PendingNodeAction::OpenEditor(node.path.clone()));
        }
        ui.separator();
    }

    if isRoot || isTriSurface || isPolyMesh || node.kind == CaseNodeKind::CadMeshFile {
        uiKit::contextSubMenu(ui, tokens, cm, Some(SvgIcon::Wrench), "OpenFOAM Utilities", |ui, sm| {
            let rootPb = caseRoot.to_path_buf();
            if uiKit::menuItem(
                ui,
                tokens,
                sm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::GridMesh),
                    ..uiKit::MenuItem::new("Run blockMesh")
                },
            ) {
                *ctxAction = Some(PendingNodeAction::RunFoam {
                    label: "blockMesh".into(),
                    cmd: "blockMesh".into(),
                    caseDir: rootPb.clone(),
                });
            }
            if uiKit::menuItem(
                ui,
                tokens,
                sm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::Split),
                    ..uiKit::MenuItem::new("Run surfaceFeatureExtract")
                },
            ) {
                *ctxAction = Some(PendingNodeAction::RunFoam {
                    label: "surfaceFeatureExtract".into(),
                    cmd: "surfaceFeatureExtract".into(),
                    caseDir: rootPb.clone(),
                });
            }
            if uiKit::menuItem(
                ui,
                tokens,
                sm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::Layers),
                    ..uiKit::MenuItem::new("Run snappyHexMesh -overwrite")
                },
            ) {
                *ctxAction = Some(PendingNodeAction::RunFoam {
                    label: "snappyHexMesh".into(),
                    cmd: "snappyHexMesh -overwrite".into(),
                    caseDir: rootPb.clone(),
                });
            }
            if uiKit::menuItem(
                ui,
                tokens,
                sm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::CheckGeom),
                    ..uiKit::MenuItem::new("Run checkMesh")
                },
            ) {
                *ctxAction = Some(PendingNodeAction::RunFoam {
                    label: "checkMesh".into(),
                    cmd: "checkMesh -allGeometry -allTopology".into(),
                    caseDir: rootPb.clone(),
                });
            }
            if node.kind == CaseNodeKind::CadMeshFile {
                let rel = node
                    .path
                    .strip_prefix(caseRoot)
                    .unwrap_or(&node.path)
                    .to_string_lossy()
                    .replace('\\', "/");
                if uiKit::menuItem(
                    ui,
                    tokens,
                    sm,
                    uiKit::MenuItem {
                        icon: Some(SvgIcon::CheckGeom),
                        ..uiKit::MenuItem::new("Run surfaceCheck")
                    },
                ) {
                    *ctxAction = Some(PendingNodeAction::RunFoam {
                        label: "surfaceCheck".into(),
                        cmd: format!("surfaceCheck \"{rel}\""),
                        caseDir: rootPb.clone(),
                    });
                }
            }
            if uiKit::menuItem(
                ui,
                tokens,
                sm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::Download),
                    ..uiKit::MenuItem::new("Run foamToVTK")
                },
            ) {
                *ctxAction = Some(PendingNodeAction::RunFoam {
                    label: "foamToVTK".into(),
                    cmd: "foamToVTK -latestTime".into(),
                    caseDir: rootPb.clone(),
                });
            }
            ui.separator();
            if uiKit::menuItem(
                ui,
                tokens,
                sm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::Trash),
                    danger: true,
                    ..uiKit::MenuItem::new("Clean Case (Time Dirs & Logs)...")
                },
            ) {
                *ctxAction = Some(PendingNodeAction::CleanCase(rootPb));
            }
        });
        ui.separator();
    }

    let targetDir = if isDir {
        node.path.clone()
    } else {
        node.path.parent().unwrap_or(caseRoot).to_path_buf()
    };
    if uiKit::menuItem(
        ui,
        tokens,
        cm,
        uiKit::MenuItem {
            icon: Some(SvgIcon::Terminal),
            ..uiKit::MenuItem::new("Open in Terminal (cd)")
        },
    ) {
        *ctxAction = Some(PendingNodeAction::OpenTerminal(targetDir));
    }
    if !remoteMode
        && uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::ExternalLink),
                ..uiKit::MenuItem::new("Reveal in Explorer")
            },
        )
    {
        *ctxAction = Some(PendingNodeAction::RevealExplorer(node.path.clone()));
    }
    if uiKit::menuItem(
        ui,
        tokens,
        cm,
        uiKit::MenuItem {
            icon: Some(SvgIcon::RefreshCw),
            shortcut: "F5",
            ..uiKit::MenuItem::new("Refresh Case Tree")
        },
    ) {
        *ctxAction = Some(PendingNodeAction::Refresh);
    }

    ui.separator();

    if isDir {
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::FilePlus),
                ..uiKit::MenuItem::new("New File...")
            },
        ) {
            *ctxAction = Some(PendingNodeAction::NewFile(node.path.clone()));
        }
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::Folder),
                ..uiKit::MenuItem::new("New Folder...")
            },
        ) {
            *ctxAction = Some(PendingNodeAction::NewFolder(node.path.clone()));
        }
    } else if uiKit::menuItem(
        ui,
        tokens,
        cm,
        uiKit::MenuItem {
            icon: Some(SvgIcon::File),
            ..uiKit::MenuItem::new("Duplicate File")
        },
    ) {
        *ctxAction = Some(PendingNodeAction::Duplicate(node.path.clone()));
    }

    if uiKit::menuItem(
        ui,
        tokens,
        cm,
        uiKit::MenuItem {
            icon: Some(SvgIcon::FileText),
            ..uiKit::MenuItem::new("Copy Relative Path")
        },
    ) {
        let rel = node
            .path
            .strip_prefix(caseRoot)
            .unwrap_or(&node.path)
            .to_string_lossy()
            .replace('\\', "/");
        *ctxAction = Some(PendingNodeAction::CopyText {
            text: rel,
            desc: "relative path".into(),
        });
    }
    if uiKit::menuItem(
        ui,
        tokens,
        cm,
        uiKit::MenuItem {
            icon: Some(SvgIcon::FileText),
            ..uiKit::MenuItem::new("Copy Full Path")
        },
    ) {
        *ctxAction = Some(PendingNodeAction::CopyText {
            text: node.path.display().to_string(),
            desc: "full path".into(),
        });
    }

    if isDir {
        ui.separator();
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::ChevronDown),
                ..uiKit::MenuItem::new("Expand All")
            },
        ) {
            *ctxAction = Some(PendingNodeAction::ExpandAll(node.path.clone()));
        }
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::ChevronsUp),
                ..uiKit::MenuItem::new("Collapse All")
            },
        ) {
            *ctxAction = Some(PendingNodeAction::CollapseAll);
        }
    }

    if !isRoot {
        ui.separator();
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::PencilSketch),
                shortcut: "F2",
                ..uiKit::MenuItem::new("Rename...")
            },
        ) {
            *ctxAction = Some(PendingNodeAction::Rename(node.path.clone()));
        }
        let targets = if selectedSet.len() > 1 && selectedSet.contains(&node.path) {
            selectedSet.iter().cloned().collect()
        } else {
            vec![node.path.clone()]
        };
        let delLbl = if targets.len() > 1 {
            format!("Delete ({} items)...", targets.len())
        } else {
            "Delete...".into()
        };
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::Trash),
                shortcut: "Del",
                danger: true,
                ..uiKit::MenuItem::new(&delLbl)
            },
        ) {
            *ctxAction = Some(PendingNodeAction::Delete(targets));
        }
    }
}

fn handleNodeAction(
    ctx: &egui::Context,
    state: &mut CaseBrowserState,
    act: PendingNodeAction,
    needRefresh: &mut bool,
) {
    match act {
        PendingNodeAction::OpenEditor(p) => state.openFileInEditor(&p),
        PendingNodeAction::OpenOsDefault(p) => {
            if !state.remoteMode {
                openWithOsDefault(&p);
            }
        }
        PendingNodeAction::LoadViewport(paths) => {
            state
                .pendingActions
                .push(CaseBrowserAction::LoadFilesIntoViewport(paths));
        }
        PendingNodeAction::LoadPolyMeshSkin(polyDir) => {
            state
                .pendingActions
                .push(CaseBrowserAction::LoadPolyMeshSkin(polyDir));
        }
        PendingNodeAction::RunFoam { label, cmd, caseDir } => {
            state.pendingActions.push(CaseBrowserAction::RunOpenFoamCommand {
                label,
                command: cmd,
                caseDir,
            });
        }
        PendingNodeAction::CleanCase(caseDir) => {
            state.modal = Some(FileModal::CleanCase { caseDir });
        }
        PendingNodeAction::OpenTerminal(dir) => {
            state.pendingActions.push(CaseBrowserAction::OpenInTerminal(dir));
        }
        PendingNodeAction::RevealExplorer(p) => {
            if !state.remoteMode {
                revealInExplorer(&p);
            }
        }
        PendingNodeAction::NewFile(parent) => {
            state.modal = Some(FileModal::NewFile {
                parent,
                name: String::new(),
                err: String::new(),
            });
        }
        PendingNodeAction::NewFolder(parent) => {
            state.modal = Some(FileModal::NewFolder {
                parent,
                name: String::new(),
                err: String::new(),
            });
        }
        PendingNodeAction::Duplicate(p) => {
            if let (Some(root), Some(parent)) = (&state.rootPath, p.parent()) {
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
                let ext = p.extension().and_then(|s| s.to_str());
                let mut target = if let Some(ext) = ext {
                    parent.join(format!("{stem}_copy.{ext}"))
                } else {
                    parent.join(format!("{stem}_copy"))
                };
                let mut idx = 2usize;
                while state.rootNode.as_ref().is_some_and(|r| nodePathExists(r, &target)) {
                    target = if let Some(ext) = ext {
                        parent.join(format!("{stem}_copy{idx}.{ext}"))
                    } else {
                        parent.join(format!("{stem}_copy{idx}"))
                    };
                    idx += 1;
                }
                state.pendingActions.push(CaseBrowserAction::CaseFileOp {
                    caseDir: root.to_string_lossy().into_owned(),
                    opKind: "copy".into(),
                    relPath: relPathFromRoot(root, &p),
                    destRelPath: relPathFromRoot(root, &target),
                });
            }
        }
        PendingNodeAction::Rename(target) => {
            let cur = target
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            state.modal = Some(FileModal::Rename {
                target,
                name: cur,
                err: String::new(),
            });
        }
        PendingNodeAction::Delete(targets) => {
            state.modal = Some(FileModal::Delete { targets });
        }
        PendingNodeAction::CopyText { text, desc } => {
            ctx.copy_text(text.clone());
            state
                .pendingActions
                .push(CaseBrowserAction::Log(format!("Command: Copied {desc}: {text}")));
        }
        PendingNodeAction::ExpandAll(dir) => state.expandAllUnder(&dir),
        PendingNodeAction::CollapseAll => state.collapseAll(),
        PendingNodeAction::Refresh => *needRefresh = true,
    }
}

fn showFileModals(ctx: &egui::Context, tokens: Tokens, state: &mut CaseBrowserState) {
    let Some(mut modal) = state.modal.take() else {
        return;
    };
    let mut keepOpen = true;

    match &mut modal {
        FileModal::NewFile { parent, name, err } => {
            let sub = format!("Folder: {}", parent.display());
            let fieldLbl = if err.is_empty() {
                "File Name".to_string()
            } else {
                format!("File Name — {err}")
            };
            match uiKit::promptModal(
                ctx,
                tokens,
                "cb_new_file",
                "New File in OpenFOAM Case",
                SvgIcon::FilePlus,
                Some(&sub),
                &fieldLbl,
                name,
                "e.g. blockMeshDict, U, Allrun",
                "Create",
            ) {
                DialogOutcome::Apply => {
                    let trimmed = name.trim();
                    if !isValidEntryName(trimmed) {
                        *err = "Invalid file name.".into();
                    } else if let Some(ref root) = state.rootPath {
                        let dest = parent.join(trimmed);
                        if state.rootNode.as_ref().is_some_and(|r| nodePathExists(r, &dest)) {
                            *err = "File already exists.".into();
                        } else {
                            state.pendingActions.push(CaseBrowserAction::CaseFileOp {
                                caseDir: root.to_string_lossy().into_owned(),
                                opKind: "newFile".into(),
                                relPath: relPathFromRoot(root, &dest),
                                destRelPath: String::new(),
                            });
                            keepOpen = false;
                        }
                    }
                }
                DialogOutcome::Cancel | DialogOutcome::Closed => keepOpen = false,
                _ => {}
            }
        }
        FileModal::NewFolder { parent, name, err } => {
            let sub = format!("Parent: {}", parent.display());
            let fieldLbl = if err.is_empty() {
                "Folder Name".to_string()
            } else {
                format!("Folder Name — {err}")
            };
            match uiKit::promptModal(
                ctx,
                tokens,
                "cb_new_folder",
                "New Folder in OpenFOAM Case",
                SvgIcon::Folder,
                Some(&sub),
                &fieldLbl,
                name,
                "e.g. triSurface, 0.orig",
                "Create",
            ) {
                DialogOutcome::Apply => {
                    let trimmed = name.trim();
                    if !isValidEntryName(trimmed) {
                        *err = "Invalid folder name.".into();
                    } else if let Some(ref root) = state.rootPath {
                        let dest = parent.join(trimmed);
                        state.pendingActions.push(CaseBrowserAction::CaseFileOp {
                            caseDir: root.to_string_lossy().into_owned(),
                            opKind: "mkdir".into(),
                            relPath: relPathFromRoot(root, &dest),
                            destRelPath: String::new(),
                        });
                        keepOpen = false;
                    }
                }
                DialogOutcome::Cancel | DialogOutcome::Closed => keepOpen = false,
                _ => {}
            }
        }
        FileModal::Rename { target, name, err } => {
            let sub = target.display().to_string();
            let fieldLbl = if err.is_empty() {
                "New Name".to_string()
            } else {
                format!("New Name — {err}")
            };
            match uiKit::promptModal(
                ctx,
                tokens,
                "cb_rename_entry",
                "Rename Case Entry",
                SvgIcon::FileText,
                Some(&sub),
                &fieldLbl,
                name,
                "",
                "Rename",
            ) {
                DialogOutcome::Apply => {
                    let trimmed = name.trim();
                    if !isValidEntryName(trimmed) {
                        *err = "Invalid name.".into();
                    } else if let (Some(root), Some(parent)) = (&state.rootPath, target.parent()) {
                        let dest = parent.join(trimmed);
                        state.pendingActions.push(CaseBrowserAction::CaseFileOp {
                            caseDir: root.to_string_lossy().into_owned(),
                            opKind: "rename".into(),
                            relPath: relPathFromRoot(root, target),
                            destRelPath: relPathFromRoot(root, &dest),
                        });
                        keepOpen = false;
                    }
                }
                DialogOutcome::Cancel | DialogOutcome::Closed => keepOpen = false,
                _ => {}
            }
        }
        FileModal::Delete { targets } => {
            let msg = if targets.len() == 1 {
                format!("Move '{}' to Recycle Bin?", targets[0].display())
            } else {
                format!("Move {} selected items to Recycle Bin?", targets.len())
            };
            match uiKit::confirmModal(
                ctx,
                tokens,
                "cb_confirm_delete",
                "Move to Recycle Bin",
                SvgIcon::Trash,
                &msg,
                Some("Items will be moved to the Windows Recycle Bin."),
                "Delete",
                true,
            ) {
                DialogOutcome::Apply => {
                    if let Some(ref root) = state.rootPath {
                        let caseDirStr = root.to_string_lossy().into_owned();
                        for t in targets.iter() {
                            state.pendingActions.push(CaseBrowserAction::CaseFileOp {
                                caseDir: caseDirStr.clone(),
                                opKind: "recycleDelete".into(),
                                relPath: relPathFromRoot(root, t),
                                destRelPath: String::new(),
                            });
                        }
                    }
                    state.selected.clear();
                    state.primarySelected = None;
                    keepOpen = false;
                }
                DialogOutcome::Cancel | DialogOutcome::Closed => keepOpen = false,
                _ => {}
            }
        }
        FileModal::CleanCase { caseDir } => {
            match uiKit::confirmModal(
                ctx,
                tokens,
                "cb_clean_case",
                "Clean OpenFOAM Case",
                SvgIcon::Wrench,
                "Remove computed time directories (> 0), processor* folders, postProcessing/, and log.* files?",
                Some("Preserves 0/, constant/triSurface/, system/, and freeFOAM/."),
                "Clean Case",
                false,
            ) {
                DialogOutcome::Apply => {
                    state.pendingActions.push(CaseBrowserAction::CaseFileOp {
                        caseDir: caseDir.to_string_lossy().into_owned(),
                        opKind: "cleanCase".into(),
                        relPath: String::new(),
                        destRelPath: String::new(),
                    });
                    keepOpen = false;
                }
                DialogOutcome::Cancel | DialogOutcome::Closed => keepOpen = false,
                _ => {}
            }
        }
    }

    if keepOpen {
        state.modal = Some(modal);
    }
}

fn showDictEditorWindow(ctx: &egui::Context, tokens: Tokens, state: &mut CaseBrowserState) {
    let Some(ref mut ed) = state.editor else {
        return;
    };
    let mut open = true;
    let fileName = ed
        .path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("dict")
        .to_string();
    let title = if ed.dirty {
        format!("OpenFOAM Editor — {fileName} *")
    } else {
        format!("OpenFOAM Editor — {fileName}")
    };

    let mut saveNow = false;
    let mut reloadNow = false;

    let screen = ctx.content_rect();
    let defSize = vec2(
        (screen.width() * 0.52).clamp(440.0, 860.0),
        (screen.height() * 0.60).clamp(300.0, 680.0),
    );
    let subPath = ed.path.display().to_string();
    let mut dcfg = crate::ui::dialogs::DialogShellConfig::floating(
        "ff_openfoam_dict_editor",
        &title,
        SvgIcon::FileCode,
    );
    let isVirtual = ed.largeLines.is_some();
    dcfg.subtitle = Some(&subPath);
    dcfg.width = defSize.x;
    dcfg.maxBodyHeight = defSize.y;
    dcfg.resizable = false;
    dcfg.disableBodyScroll = true;
    dcfg.allowPopout = false;
    dcfg.showFooter = true;
    dcfg.primaryLabel = "Save (LF)";
    dcfg.primaryIcon = Some(SvgIcon::Save);
    dcfg.primaryDisabled = isVirtual;
    dcfg.primaryDisabledReason = isVirtual.then_some("Read-only virtual view for large log");
    dcfg.cancelLabel = "Close";
    dcfg.showCancel = true;
    dcfg.extraLabel = Some("Reload");

    let dlgOutcome = crate::ui::dialogs::DialogShell::show(ctx, tokens, &dcfg, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Inline);
        if !isVirtual && ui.input(|i| i.modifiers.ctrl && i.key_pressed(Key::S)) {
            saveNow = true;
        }

        let statusH = m.rowH;
        let maxBodyH = (defSize.y - statusH - m.gapY * 3.0).max(120.0);
        if let Some(ref vlines) = ed.largeLines {
            let lineH = ui.text_style_height(&egui::TextStyle::Monospace).max(m.fontSz * 1.25);
            egui::ScrollArea::both()
                .id_salt("ff_dict_editor_code_scroll")
                .max_height(maxBodyH)
                .auto_shrink([false, true])
                .show_rows(ui, lineH, vlines.len(), |ui, rowRange| {
                    for row in rowRange {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&vlines[row])
                                    .monospace()
                                    .size(m.fontSz)
                                    .color(tokens.textPrimary),
                            )
                            .extend(),
                        );
                    }
                });
        } else {
            if uiKit::codeEditor(
                ui,
                tokens,
                "ff_dict_editor_code_scroll",
                &mut ed.content,
                maxBodyH,
                "",
                false,
                &[],
            ) {
                ed.dirty = true;
                ed.status = "Modified (unsaved)".into();
            }
        }

        ui.add_space(m.gapY);
        uiKit::splitRow(
            ui,
            UiDensity::Inline,
            |ui, im| {
                uiKit::rowLabel(ui, tokens, im, &ed.status, tokens.textMuted, false, false, false);
            },
            |ui, im| {
                let lines = ed
                    .largeLines
                    .as_ref()
                    .map(|v| v.len())
                    .unwrap_or_else(|| ed.content.lines().count());
                let sizeLabel = if ed.rawByteLen >= 1024 * 1024 {
                    format!("{lines} lines · {:.1} MB · UTF-8 · LF", ed.rawByteLen as f64 / (1024.0 * 1024.0))
                } else {
                    format!("{lines} lines · UTF-8 · LF (OpenFOAM)")
                };
                uiKit::rowLabel(
                    ui,
                    tokens,
                    im,
                    &sizeLabel,
                    tokens.textMuted,
                    false,
                    true,
                    false,
                );
            },
        );
    });
    match dlgOutcome {
        DialogOutcome::Apply => saveNow = !isVirtual,
        DialogOutcome::Extra => reloadNow = true,
        DialogOutcome::Closed | DialogOutcome::Cancel => open = false,
        _ => {}
    }

    if saveNow && !isVirtual {
        let normalized = ed.content.replace("\r\n", "\n");
        let fullBytes = unfoldNonUniformLists(&normalized, &ed.foldedBlocks);
        if let Some(ref root) = state.rootPath {
            let rel = relPathFromRoot(root, &ed.path);
            ed.content = normalized;
            ed.status = "Saving via Engine...".into();
            state.pendingActions.push(CaseBrowserAction::WriteRemoteFile {
                caseDir: root.to_string_lossy().into_owned(),
                relPath: rel,
                content: fullBytes,
            });
        }
    } else if reloadNow {
        if let Some(ref root) = state.rootPath {
            let rel = relPathFromRoot(root, &ed.path);
            state.pendingActions.push(CaseBrowserAction::ReadRemoteFile {
                caseDir: root.to_string_lossy().into_owned(),
                relPath: rel,
            });
        }
    }

    if !open {
        state.editor = None;
    }
}

fn buildCaseRoot(root: &Path) -> CaseNode {
    let name = root
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Case")
        .to_string();
    CaseNode {
        name,
        path: root.to_path_buf(),
        kind: CaseNodeKind::CaseRoot,
        sizeBytes: 0,
        children: Vec::new(),
        childrenLoaded: false,
    }
}

fn relPathFromRoot(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn nodePathExists(node: &CaseNode, target: &Path) -> bool {
    if node.path == target {
        return true;
    }
    node.children.iter().any(|c| nodePathExists(c, target))
}

fn isTimeDirectory(name: &str) -> bool {
    if name == "0" || name == "0.orig" {
        return true;
    }
    if name.is_empty() || name.starts_with('-') || name.starts_with('+') {
        return false;
    }
    name.parse::<f64>().is_ok_and(|v| v.is_finite() && v >= 0.0)
}

fn isCadOrMeshFile(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "stl" | "obj" | "stp" | "step" | "igs" | "iges" | "brep" | "cadm" | "smb"
            )
        })
}

fn isMediaFile(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "bmp" | "gif" | "svg" | "webp" | "mp4" | "avi" | "mkv" | "pdf" | "html" | "htm"
            )
        })
}

fn isScriptName(name: &str) -> bool {
    matches!(name, "Allrun" | "Allclean" | "Allmesh" | "Alltest")
        || name.ends_with(".sh")
        || name.ends_with(".ps1")
        || name.ends_with(".bat")
}

fn isOpenfoamDictName(path: &Path, name: &str, caseRoot: &Path) -> bool {
    if name.ends_with("Dict")
        || name.ends_with(".dict")
        || matches!(
            name,
            "fvSchemes"
                | "fvSolution"
                | "fvOptions"
                | "transportProperties"
                | "turbulenceProperties"
                | "momentumTransport"
                | "physicalProperties"
                | "thermophysicalProperties"
                | "g"
                | "boundary"
                | "U"
                | "p"
                | "p_rgh"
                | "k"
                | "omega"
                | "epsilon"
                | "nut"
                | "nuTilda"
                | "T"
                | "alphat"
                | "alpha.water"
        )
    {
        return true;
    }
    if let Ok(rel) = path.strip_prefix(caseRoot)
        && let Some(first) = rel.components().next()
    {
        let firstS = first.as_os_str().to_string_lossy();
        if firstS == "system" || isTimeDirectory(&firstS) {
            return path.extension().is_none();
        }
    }
    false
}

fn cmpNameIgnoreCase(a: &str, b: &str) -> std::cmp::Ordering {
    for (ba, bb) in a.bytes().zip(b.bytes()) {
        let ca = ba.to_ascii_lowercase();
        let cb = bb.to_ascii_lowercase();
        if ca != cb {
            return ca.cmp(&cb);
        }
    }
    a.len().cmp(&b.len())
}

fn containsIgnoreAsciiCase(haystack: &str, needleLc: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needleLc.as_bytes();
    if n.is_empty() {
        return true;
    }
    if n.len() > h.len() {
        return false;
    }
    for start in 0..=(h.len() - n.len()) {
        if h[start..start + n.len()]
            .iter()
            .zip(n.iter())
            .all(|(a, b)| a.to_ascii_lowercase() == *b)
        {
            return true;
        }
    }
    false
}

fn findNode<'a>(node: &'a CaseNode, target: &Path) -> Option<&'a CaseNode> {
    if node.path == target {
        return Some(node);
    }
    for ch in &node.children {
        if target.starts_with(&ch.path)
            && let Some(found) = findNode(ch, target)
        {
            return Some(found);
        }
    }
    None
}

fn findNodeMut<'a>(node: &'a mut CaseNode, target: &Path) -> Option<&'a mut CaseNode> {
    if node.path == target {
        return Some(node);
    }
    for ch in &mut node.children {
        if target.starts_with(&ch.path)
            && let Some(found) = findNodeMut(ch, target)
        {
            return Some(found);
        }
    }
    None
}

fn mergeScannedChildren(target: &mut CaseNode, mut fresh: Vec<CaseNode>) {
    let mut existingByName: HashMap<String, CaseNode> = HashMap::with_capacity(target.children.len());
    for ch in target.children.drain(..) {
        existingByName.insert(ch.name.clone(), ch);
    }
    for entry in &mut fresh {
        if entry.kind.isDir()
            && let Some(prev) = existingByName.remove(&entry.name)
            && prev.kind.isDir()
            && prev.childrenLoaded
        {
            entry.children = prev.children;
            entry.childrenLoaded = true;
        }
    }
    sortCaseNodes(&mut fresh);
    target.children = fresh;
}

fn scanLocalDirShallow(
    scanGen: u64,
    rootPath: PathBuf,
    targetDir: PathBuf,
    computeSig: bool,
) -> LocalScanResult {
    let mut entries = Vec::new();
    let mut sig: u64 = 14695981039346656037;
    if let Ok(rd) = std::fs::read_dir(&targetDir) {
        for item in rd.flatten() {
            let path = item.path();
            let name = item.file_name().to_string_lossy().into_owned();
            if name == ".git" {
                continue;
            }
            let Ok(ft) = item.file_type() else {
                continue;
            };
            let isDir = ft.is_dir();
            let sizeBytes = if isDir {
                0
            } else {
                item.metadata().map(|m| m.len()).unwrap_or(0)
            };
            let kind = classifyRemoteNodeKind(&path, &name, isDir, &rootPath);
            if computeSig
                && !isDir
                && !name.ends_with(".log")
                && !name.starts_with("log.")
            {
                for &b in name.as_bytes() {
                    sig ^= b as u64;
                    sig = sig.wrapping_mul(1099511628211);
                }
                sig ^= sizeBytes;
                sig = sig.wrapping_mul(1099511628211);
            }
            if computeSig && isDir && matches!(name.as_str(), "system" | "0" | "constant") {
                if let Ok(subRd) = std::fs::read_dir(&path) {
                    let mut subItems: Vec<(String, u64)> = Vec::new();
                    for sub in subRd.flatten() {
                        let subName = sub.file_name().to_string_lossy().into_owned();
                        if matches!(subName.as_str(), "polyMesh" | "triSurface")
                            || subName.ends_with(".log")
                            || subName.starts_with("log.")
                        {
                            continue;
                        }
                        let subFt = match sub.file_type() {
                            Ok(t) => t,
                            Err(_) => continue,
                        };
                        if !subFt.is_dir() {
                            let sz = sub.metadata().map(|m| m.len()).unwrap_or(0);
                            subItems.push((subName, sz));
                        }
                    }
                    subItems.sort_by(|a, b| a.0.cmp(&b.0));
                    for (sn, sz) in subItems {
                        for &b in sn.as_bytes() {
                            sig ^= b as u64;
                            sig = sig.wrapping_mul(1099511628211);
                        }
                        sig ^= sz;
                        sig = sig.wrapping_mul(1099511628211);
                    }
                }
            }
            entries.push(CaseNode {
                name,
                path,
                kind,
                sizeBytes,
                children: Vec::new(),
                childrenLoaded: !isDir,
            });
        }
    }
    sortCaseNodes(&mut entries);
    LocalScanResult {
        scanGen,
        rootPath,
        targetDir,
        entries,
        dirSignature: computeSig.then_some(sig),
    }
}

fn insertTempTreeEntry(
    parent: &mut TempTreeNode,
    caseRoot: &Path,
    segs: &[&str],
    isDir: bool,
    sizeBytes: u64,
) {
    if segs.is_empty() {
        return;
    }
    let name = segs[0];
    let last = segs.len() == 1;
    let nodeIsDir = if last { isDir } else { true };
    let idx = if let Some(&existing) = parent.childMap.get(name) {
        existing
    } else {
        let childPath = parent.node.path.join(name);
        let kind = classifyRemoteNodeKind(&childPath, name, nodeIsDir, caseRoot);
        let newIdx = parent.children.len();
        parent.childMap.insert(name.to_string(), newIdx);
        parent.children.push(TempTreeNode {
            node: CaseNode {
                name: name.to_string(),
                path: childPath,
                kind,
                sizeBytes: if last && !nodeIsDir { sizeBytes } else { 0 },
                children: Vec::new(),
                childrenLoaded: true,
            },
            childMap: HashMap::new(),
            children: Vec::new(),
        });
        newIdx
    };
    if !last {
        insertTempTreeEntry(&mut parent.children[idx], caseRoot, &segs[1..], isDir, sizeBytes);
    }
}

fn finalizeTempTree(mut temp: TempTreeNode) -> CaseNode {
    let mut children: Vec<CaseNode> = temp.children.into_iter().map(finalizeTempTree).collect();
    sortCaseNodes(&mut children);
    temp.node.children = children;
    temp.node
}

fn classifyRemoteNodeKind(path: &Path, name: &str, isDir: bool, caseRoot: &Path) -> CaseNodeKind {
    if isDir {
        let isRootChild = path.parent().is_some_and(|p| p == caseRoot);
        if isRootChild && isTimeDirectory(name) {
            return CaseNodeKind::TimeDir;
        }
        if isRootChild && name == "constant" {
            return CaseNodeKind::ConstantDir;
        }
        if isRootChild && name == "system" {
            return CaseNodeKind::SystemDir;
        }
        return CaseNodeKind::Directory;
    }
    if isCadOrMeshFile(path) {
        return CaseNodeKind::CadMeshFile;
    }
    if isMediaFile(path) {
        return CaseNodeKind::MediaFile;
    }
    if name.ends_with(".foam") || name.ends_with(".OpenFOAM") {
        return CaseNodeKind::FoamMarker;
    }
    if isScriptName(name) {
        return CaseNodeKind::ScriptFile;
    }
    if name.starts_with("log.") || name.ends_with(".log") {
        return CaseNodeKind::LogFile;
    }
    if isOpenfoamDictName(path, name, caseRoot) {
        return CaseNodeKind::DictFile;
    }
    CaseNodeKind::File
}

fn sortCaseNodes(nodes: &mut [CaseNode]) {
    nodes.sort_by(|a, b| {
        b.kind
            .isDir()
            .cmp(&a.kind.isDir())
            .then_with(|| cmpNameIgnoreCase(&a.name, &b.name))
    });
}

fn computeFilterMatches(node: &CaseNode, filterLc: &str, cache: &mut HashMap<PathBuf, bool>) -> bool {
    let mut matched = containsIgnoreAsciiCase(&node.name, filterLc);
    for ch in &node.children {
        if computeFilterMatches(ch, filterLc, cache) {
            matched = true;
        }
    }
    cache.insert(node.path.clone(), matched);
    matched
}

fn collectFlatRowsNoFilter(
    node: &CaseNode,
    ancestors: &mut Vec<bool>,
    isLast: bool,
    expanded: &BTreeSet<PathBuf>,
    out: &mut Vec<FlatCaseRow>,
) {
    let isDir = node.kind.isDir();
    let isExpanded = isDir && expanded.contains(&node.path);
    out.push(FlatCaseRow {
        path: node.path.clone(),
        name: node.name.clone(),
        kind: node.kind,
        sizeBytes: node.sizeBytes,
        ancestorsContinue: ancestors.clone(),
        isLast,
        isDir,
        isExpanded,
    });
    if isExpanded {
        ancestors.push(!isLast);
        let n = node.children.len();
        for (idx, ch) in node.children.iter().enumerate() {
            collectFlatRowsNoFilter(ch, ancestors, idx + 1 == n, expanded, out);
        }
        ancestors.pop();
    }
}

fn collectFlatRowsFiltered(
    node: &CaseNode,
    ancestors: &mut Vec<bool>,
    isLast: bool,
    matchCache: &HashMap<PathBuf, bool>,
    out: &mut Vec<FlatCaseRow>,
) {
    let isDir = node.kind.isDir();
    out.push(FlatCaseRow {
        path: node.path.clone(),
        name: node.name.clone(),
        kind: node.kind,
        sizeBytes: node.sizeBytes,
        ancestorsContinue: ancestors.clone(),
        isLast,
        isDir,
        isExpanded: isDir,
    });
    if isDir {
        let visChildren: Vec<&CaseNode> = node
            .children
            .iter()
            .filter(|c| matchCache.get(&c.path).copied().unwrap_or(false))
            .collect();
        ancestors.push(!isLast);
        let n = visChildren.len();
        for (idx, ch) in visChildren.into_iter().enumerate() {
            collectFlatRowsFiltered(ch, ancestors, idx + 1 == n, matchCache, out);
        }
        ancestors.pop();
    }
}



fn isValidEntryName(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
}

fn formatBytesCompact(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes}B")
    } else if bytes < 1024 * 1024 {
        format!("{:.0}K", bytes as f64 / 1024.0)
    } else {
        format!("{:.1}M", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn openWithOsDefault(path: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

fn revealInExplorer(path: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
    }
}



