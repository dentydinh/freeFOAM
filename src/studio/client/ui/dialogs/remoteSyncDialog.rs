use crate::ui::dialogs::{DialogOutcome, DialogShell, DialogShellConfig};
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::Tokens;
use crate::ui::uiKit::{self, BannerKind, ChipTone, UiDensity, UiMetrics};
use egui::{RichText, Ui};
use freeFOAMProtocol::RemoteCaseSummary;
use freeFOAMProtocol::caseArchive::{
    BASE_MESH_WARN_BYTES, CaseScanSummary, CaseSyncFilter, formatBytesHuman, scanCaseDir,
};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RemoteSyncView {
    #[default]
    ConfirmUpload,
    BrowseServer,
}

#[derive(Debug, Clone, Default)]
pub struct RemoteSyncDialogState {
    pub open: bool,
    pub view: RemoteSyncView,
    pub localCaseDir: PathBuf,
    pub caseName: String,
    pub serverWorkspace: String,
    pub remoteHostLabel: String,
    pub scan: CaseScanSummary,
    pub filter: CaseSyncFilter,
    pub serverCases: Vec<RemoteCaseSummary>,
    pub serverCasesLoaded: bool,
    pub busy: bool,
    pub statusMsg: String,
    pub errorMsg: Option<String>,
}

impl RemoteSyncDialogState {
    pub fn openForLocalDir(&mut self, dir: PathBuf, remoteHost: String, serverWorkspace: String) {
        let scan = scanCaseDir(&dir);
        let filter = scan.recommendedFilter();
        let caseName = dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("remoteCase")
            .to_string();
        self.open = true;
        self.view = RemoteSyncView::ConfirmUpload;
        self.localCaseDir = dir;
        self.caseName = caseName;
        self.serverWorkspace = if serverWorkspace.trim().is_empty() {
            "~/freeFOAM_cases".into()
        } else {
            serverWorkspace
        };
        self.remoteHostLabel = remoteHost;
        self.scan = scan;
        self.filter = filter;
        self.busy = false;
        self.statusMsg.clear();
        self.errorMsg = None;
    }

    pub fn targetServerPath(&self) -> String {
        let base = self.serverWorkspace.trim().trim_end_matches('/');
        format!("{base}/{}", self.caseName.trim())
    }
}

#[derive(Default)]
pub struct RemoteSyncDialogEvents {
    pub uploadConfirmed: Option<(PathBuf, String, String, CaseSyncFilter)>,
    pub refreshServerCases: bool,
    pub openServerCase: Option<String>,
}

pub fn showRemoteSyncDialog(
    ctx: &egui::Context,
    tokens: Tokens,
    state: &mut RemoteSyncDialogState,
) -> RemoteSyncDialogEvents {
    let mut ev = RemoteSyncDialogEvents::default();
    if !state.open {
        return ev;
    }

    let screen = ctx.content_rect();
    let mut cfg = DialogShellConfig::modal(
        "ff_remote_sync_confirm_dialog",
        "Remote Case Sync & Upload",
        SvgIcon::Server,
    );
    cfg.subtitle = Some("Select case components to upload to remote compute host");
    cfg.width = (screen.width() * 0.48).clamp(560.0, 720.0);
    cfg.maxBodyHeight = (screen.height() * 0.64).clamp(380.0, 580.0);
    cfg.primaryBusy = state.busy;
    match state.view {
        RemoteSyncView::ConfirmUpload => {
            cfg.primaryLabel = if state.busy { "Uploading..." } else { "Upload & Open" };
            cfg.primaryIcon = Some(SvgIcon::Upload);
            cfg.primaryDisabled = state.busy || state.caseName.trim().is_empty();
            cfg.primaryDisabledReason = Some(if state.busy { "Upload in progress..." } else { "Enter a remote case name first" });
            cfg.extraLabel = Some("Browse Server Cases...");
        }
        RemoteSyncView::BrowseServer => {
            cfg.primaryLabel = "Refresh List";
            cfg.primaryIcon = Some(SvgIcon::RefreshCw);
            cfg.primaryDisabled = state.busy;
            cfg.extraLabel = Some("← Back to Upload");
        }
    }

    let outcome = DialogShell::show(ctx, tokens, &cfg, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Form);

        if let Some(ref err) = state.errorMsg {
            uiKit::statusBanner(ui, tokens, BannerKind::Err, "Remote Sync Error", Some(err));
            ui.add_space(m.gapY);
        }
        if !state.statusMsg.is_empty() {
            uiKit::statusBanner(ui, tokens, BannerKind::Info, &state.statusMsg, None);
            ui.add_space(m.gapY);
        }

        match state.view {
            RemoteSyncView::ConfirmUpload => renderConfirmView(ui, tokens, m, state),
            RemoteSyncView::BrowseServer => renderBrowseServerView(ui, tokens, m, state, &mut ev),
        }
    });

    match outcome {
        DialogOutcome::Apply => match state.view {
            RemoteSyncView::ConfirmUpload => {
                state.busy = true;
                state.errorMsg = None;
                state.statusMsg = format!(
                    "Packing & uploading {} ({})...",
                    state.caseName,
                    formatBytesHuman(state.scan.selectedBytes(&state.filter))
                );
                ev.uploadConfirmed = Some((
                    state.localCaseDir.clone(),
                    state.caseName.trim().to_string(),
                    state.serverWorkspace.trim().to_string(),
                    state.filter,
                ));
            }
            RemoteSyncView::BrowseServer => {
                ev.refreshServerCases = true;
            }
        },
        DialogOutcome::Extra => match state.view {
            RemoteSyncView::ConfirmUpload => {
                state.view = RemoteSyncView::BrowseServer;
                if !state.serverCasesLoaded {
                    ev.refreshServerCases = true;
                }
            }
            RemoteSyncView::BrowseServer => {
                state.view = RemoteSyncView::ConfirmUpload;
            }
        },
        DialogOutcome::Cancel | DialogOutcome::Closed => {
            state.open = false;
            state.busy = false;
        }
        DialogOutcome::None | DialogOutcome::TogglePopout | DialogOutcome::FooterAction(_) => {}
    }
    ev
}

fn renderConfirmView(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    state: &mut RemoteSyncDialogState,
) {
    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Folder, "Transfer Target");
        uiKit::formGrid(ui, "ff_rsd_target_grid", |ui| {
            uiKit::formRowReadonly(
                ui,
                tokens,
                "Local Case",
                &state.localCaseDir.display().to_string(),
                None,
                true,
            );
            uiKit::formRow(
                ui,
                tokens,
                "Remote Case Name",
                "Target folder name on server",
                |ui, rm| {
                    uiKit::textInput(
                        ui,
                        tokens,
                        rm,
                        &mut state.caseName,
                        ui.available_width(),
                        "caseName",
                    );
                },
            );
            uiKit::formRowReadonly(
                ui,
                tokens,
                "Server Destination",
                &format!("{}:{}", state.remoteHostLabel, state.targetServerPath()),
                Some(tokens.accent),
                true,
            );
        });
    });

    ui.add_space(m.gapY);

    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Layers, "Selective Data Filter (zstd Stream)");
        uiKit::formGrid(ui, "ff_rsd_filter_grid", |ui| {
            let setupDesc = format!(
                "0/, constant/* (excl. polyMesh), triSurface/, system/, Allrun ({} files · {})",
                state.scan.setupFiles,
                formatBytesHuman(state.scan.setupBytes)
            );
            uiKit::formRowCheckbox(
                ui,
                tokens,
                "Case Setup & Geometry",
                &mut state.filter.includeSetupAndGeom,
                &setupDesc,
            );

            let meshDesc = format!(
                "constant/polyMesh/ ({} files · {})",
                state.scan.baseMeshFiles,
                formatBytesHuman(state.scan.baseMeshBytes)
            );
            uiKit::formRowCheckbox(
                ui,
                tokens,
                "Base Mesh",
                &mut state.filter.includeBaseMesh,
                &meshDesc,
            );

            let procDesc = format!(
                "processor0..N/ ({} dirs · {} files · {}) — recommend decomposePar on server",
                state.scan.processorDirs,
                state.scan.processorFiles,
                formatBytesHuman(state.scan.processorBytes)
            );
            uiKit::formRowCheckbox(
                ui,
                tokens,
                "Decomposed Domains",
                &mut state.filter.includeProcessors,
                &procDesc,
            );

            let timeDesc = format!(
                "<time>/, postProcessing/, log.* ({} dirs · {} files · {})",
                state.scan.timeDirs,
                state.scan.timeAndLogFiles,
                formatBytesHuman(state.scan.timeAndLogBytes)
            );
            uiKit::formRowCheckbox(
                ui,
                tokens,
                "Solved Times & Logs",
                &mut state.filter.includeTimeDirsAndLogs,
                &timeDesc,
            );
        });

        if state.scan.baseMeshBytes >= BASE_MESH_WARN_BYTES {
            ui.add_space(m.gapY * 0.5);
            uiKit::statusBanner(
                ui,
                tokens,
                BannerKind::Warn,
                "Large Base Mesh (>= 500 MB)",
                Some("Base polyMesh was unchecked by default. Enable it only if you need to transfer the mesh instead of meshing on the server."),
            );
        }
        if state.scan.processorBytes > 0 {
            ui.add_space(m.gapY * 0.5);
            uiKit::statusBanner(
                ui,
                tokens,
                BannerKind::Warn,
                &format!(
                    "Skipped {} of processor* domains by default",
                    formatBytesHuman(state.scan.processorBytes)
                ),
                Some("Re-run decomposePar on the remote server to avoid multi-GB uploads."),
            );
        }
    });

    ui.add_space(m.gapY);

    let origTotal = state.scan.totalBytes();
    let uploadTotal = state.scan.selectedBytes(&state.filter);
    uiKit::card(ui, tokens, |ui| {
        uiKit::row(ui, UiDensity::Form, |ui, rm| {
            uiKit::rowLabel(ui, tokens, rm, "Original Size:", tokens.textMuted, false, false, false);
            uiKit::monoChip(ui, tokens, rm, &formatBytesHuman(origTotal));
            ui.add_space(rm.gapX);
            uiKit::rowLabel(ui, tokens, rm, "Filtered Upload:", tokens.textPrimary, true, false, false);
            uiKit::chip(
                ui,
                tokens,
                rm,
                &formatBytesHuman(uploadTotal),
                if uploadTotal >= BASE_MESH_WARN_BYTES {
                    ChipTone::Warn
                } else {
                    ChipTone::Ok
                },
            );
        });
    });
}

fn renderBrowseServerView(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    state: &mut RemoteSyncDialogState,
    ev: &mut RemoteSyncDialogEvents,
) {
    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(
            ui,
            tokens,
            SvgIcon::FolderOpen,
            &format!("Server Cases ({}:{})", state.remoteHostLabel, state.serverWorkspace),
        );
        if state.serverCases.is_empty() {
            ui.label(
                RichText::new(if state.serverCasesLoaded {
                    "No existing cases found in server workspace."
                } else {
                    "Loading server case list..."
                })
                .size(m.fontSz)
                .color(tokens.textMuted),
            );
        } else {
            for item in &state.serverCases {
                uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                    uiKit::rowLabel(ui, tokens, rm, &item.name, tokens.textPrimary, true, false, false);
                    if item.hasControlDict {
                        uiKit::chip(ui, tokens, rm, "controlDict", ChipTone::Ok);
                    }
                    if item.hasPolyMesh {
                        uiKit::chip(ui, tokens, rm, "polyMesh", ChipTone::Accent);
                    }
                    if uiKit::pillBtn(
                        ui,
                        tokens,
                        rm,
                        "Open",
                        Some(SvgIcon::FolderOpen),
                        Some(tokens.accent),
                        &format!("Open remote case {}", item.path),
                    )
                    .clicked()
                    {
                        ev.openServerCase = Some(item.path.clone());
                    }
                });
            }
        }
    });
}
