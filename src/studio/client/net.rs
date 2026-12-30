use freeFOAMProtocol::caseArchive::{CaseSyncFilter, RemoteCaseEntry, packCaseArchive};
use freeFOAMProtocol::{
    CadImportOptsSpec, CadOpCodeSpec, CadOpParamsSpec, CadRpcKindSpec, CadRpcMeta, CadRpcReply,
    CadRpcRequestSpec, CadmChunk, CaseCreatePayload, CaseCreateSpecDto, CaseDictEditDto, CaseMesherSpecDto, CaseMonitorEntryDto, CaseSnapshotDto, ComputeRpcKindSpec,
    ComputeRpcReply, ComputeRpcRequestSpec, ConnectionMode, EngineMeshStats, EngineQualityStats,
    EngineRpcKindSpec, EngineRpcReply, EngineRpcRequestSpec, SectionPlaneRpcSpec, LivePhaseSpec, OpenFoamCapabilities,
    OpenFoamInstall, PtyClientFrame, PtyServerFrame, RemoteCaseSummary, TelemetryFrame,
    ActiveProcessDto, TelemetrySample, ValidationIssue, decodeCadRpcResponse, decodeComputeRpcResponse,
    decodeEngineRpcResponse, decodePtyServerFrame, decodeTelemetryFrame, encodeCadRpcRequest,
    encodeComputeRpcRequest, encodeEngineRpcRequest, encodePtyClientFrame,
};
use futures_util::{SinkExt, StreamExt};

pub use freeFOAMProtocol::CadProbeMeta as CadProbeInfo;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;
use tokio::sync::mpsc as asyncMpsc;
use tokio_tungstenite::tungstenite::Message as WsMsg;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointConfig {
    pub mode: ConnectionMode,
    pub engineUrl: String,
    pub computeUrl: String,
    pub sshTarget: Option<String>,
    pub enginePort: u16,
    pub computePort: u16,
    pub token: String,
    pub wslDistro: String,
}

#[derive(Debug, Clone)]
pub struct CadImportRequest {
    pub paths: Vec<String>,
    pub displayName: String,
    pub cacheDir: String,
    pub unitMode: String,
    pub scale: f64,
    pub tessAngleDeg: f64,
    pub featureAngleDeg: f64,
    pub keepStlSolids: bool,
    pub originMode: String,
    pub importMode: String,
    pub clearCache: bool,
}

#[derive(Debug, Clone)]
pub enum NetCmd {
    UpdateEndpoints(EndpointConfig),
    SetEngineConfig {
        threads: Option<usize>,
        idleUnloadMin: Option<u32>,
    },
    PtyCommand(String),
    PtyInput(String),
    PtyResize { cols: u16, rows: u16 },
    PtyCtrlC,
    CadProbe {
        paths: Vec<String>,
    },
    CadImport(CadImportRequest),
    CadOperation {
        opCode: CadOpCodeSpec,
        params: CadOpParamsSpec,
        cacheDir: String,
    },
    CadOperationRaw {
        opCode: CadOpCodeSpec,
        reqBytes: Vec<u8>,
    },
    ExportMeshingStl {
        path: String,
        angleDeg: f64,
        patchSpec: String,
        hiddenBodies: Vec<u32>,
        sigHex: String,
        metaPath: Option<PathBuf>,
    },
    ListActiveProcesses {
        distro: Option<String>,
    },
    KillProcessGroup {
        distro: Option<String>,
        targetPgid: u32,
        forceKill: bool,
    },
    CadLiveOp {
        phase: LivePhaseSpec,
        opCode: CadOpCodeSpec,
        params: CadOpParamsSpec,
        cacheDir: String,
    },
    CadLoadCache {
        cacheDir: String,
        chainHash: String,
        restoreName: Option<String>,
    },
    MeshLoad {
        path: String,
        caseType: String,
    },
    MeshSectionSlice {
        planes: Vec<SectionPlaneRpcSpec>,
        sliceGen: u64,
        crinkle: bool,
    },
    MeshQuality {
        metric: String,
        threshold: f64,
    },
    MeshUnload,
    RunJob {
        command: String,
        caseDir: Option<String>,
        distro: Option<String>,
    },
    StopJob,
    DiscoverOpenFoamSolvers,
    RemoteCaseCreate(CaseCreatePayload),
    RemoteCaseList {
        root: Option<String>,
    },
    RemoteCaseTutorials {
        distro: Option<String>,
    },
    CaseSnapshot {
        caseDir: String,
        distro: Option<String>,
        bashrc: Option<String>,
    },
    CasePatch {
        caseDir: String,
        distro: Option<String>,
        bashrc: Option<String>,
        edits: Vec<CaseDictEditDto>,
    },
    CaseMesher {
        caseDir: String,
        spec: CaseMesherSpecDto,
    },
    RemoteUploadArchive {
        localDir: PathBuf,
        caseName: String,
        serverWorkspace: String,
        filter: CaseSyncFilter,
    },
    RemoteExportArchive {
        caseDir: String,
        destFile: PathBuf,
        filter: CaseSyncFilter,
    },
    RemoteCaseTree {
        caseDir: String,
    },
    RemoteReadFile {
        caseDir: String,
        relPath: String,
    },
    RemoteWriteFile {
        caseDir: String,
        relPath: String,
        content: String,
    },
    WatchCaseResiduals {
        caseDir: String,
        solverId: String,
        anchorToEnd: bool,
    },
    ListWslDistros,
    CaseValidate {
        caseDir: String,
    },
    CaseMonitors {
        caseDir: String,
    },
    CaseFileOp {
        caseDir: String,
        opKind: String,
        relPath: String,
        destRelPath: String,
    },
    ClearCache {
        cacheDir: String,
    },
}

#[derive(Debug)]
pub enum NetEvent {
    Health {
        cadConnected: bool,
        computeConnected: bool,
        vtkEnabled: bool,
        vtkParallel: bool,
        smpThreads: usize,
        maxThreads: usize,
        hasEngineMesh: bool,
        engineMeshCells: u64,
    },
    PtyReady(String),
    PtyBytes(Vec<u8>),
    PtyExit(String),
    JobState(bool),
    JobLog(String),
    Telemetry(TelemetrySample),
    CadProbed(Result<CadProbeInfo, String>),
    CadmLoaded {
        name: String,
        chunk: CadmChunk,
        sourceHash: Option<String>,
        chainHash: Option<String>,
        patchNames: Vec<String>,
        stlInfo: Option<String>,
        cadMeta: Option<CadRpcMeta>,
        append: bool,
    },
    CadmRestored {
        name: String,
        chunk: CadmChunk,
        chainHash: String,
        cadMeta: Option<CadRpcMeta>,
    },
    CadCacheSynced {
        chainHash: String,
        cadMeta: Option<CadRpcMeta>,
    },
    CadLiveUpdated {
        opCode: CadOpCodeSpec,
        phase: LivePhaseSpec,
        chunk: Option<CadmChunk>,
        chainHash: Option<String>,
        cadMeta: Option<CadRpcMeta>,
    },
    CadLiveError {
        opCode: CadOpCodeSpec,
        phase: LivePhaseSpec,
        message: String,
    },
    MeshLoaded {
        chunk: CadmChunk,
        stats: EngineMeshStats,
    },
    MeshSliceLoaded {
        chunk: Option<CadmChunk>,
        crinkle: bool,
        sliceGen: u64,
        skippedStale: bool,
    },
    MeshQualityLoaded {
        chunk: CadmChunk,
        stats: EngineQualityStats,
    },
    CadError(String),
    MeshLoadError(String),
    Notice(String),
    DiscoveredSolvers {
        solvers: Vec<String>,
        installs: Vec<OpenFoamInstall>,
        capabilities: OpenFoamCapabilities,
    },
    RemoteCaseCreated(Result<(String, Vec<String>), String>),
    RemoteCaseListed(Result<(String, Vec<RemoteCaseSummary>), String>),
    RemoteTutorialsLoaded(Vec<String>),
    CaseSnapshotLoaded(Result<(String, CaseSnapshotDto), String>),
    CasePatchDone(Result<(String, Vec<String>), String>),
    CaseMesherDone(Result<(String, Vec<String>), String>),
    RemoteArchiveUploaded(Result<(String, usize), String>),
    RemoteArchiveExported(Result<(PathBuf, usize), String>),
    RemoteCaseTreeLoaded(Result<(String, Vec<RemoteCaseEntry>), String>),
    RemoteFileLoaded(Result<(String, String, String), String>),
    RemoteFileSaved(Result<(String, String, u64), String>),
    MeshingStlExported(Result<(String, String, Option<PathBuf>), String>),
    ActiveProcessesLoaded(Result<(Vec<ActiveProcessDto>, f64, f64, f64), String>),
    ProcessGroupKilled(Result<bool, String>),
    WslDistrosLoaded(Vec<String>),
    CaseValidated(Result<(String, Vec<ValidationIssue>), String>),
    CaseMonitorsLoaded(Result<(String, Vec<CaseMonitorEntryDto>), String>),
    CaseFileOpDone(Result<(String, String), String>),
    CheckMeshReported {
        ok: bool,
        failedChecks: u32,
        maxNonOrtho: f64,
        maxSkewness: f64,
        maxAspectRatio: f64,
    },
}

pub struct ClusterBridge {
    cmdTx: asyncMpsc::UnboundedSender<NetCmd>,
    evtRx: Receiver<NetEvent>,
    localChildren: Vec<Child>,
    sshTunnel: Option<Child>,
}

impl Drop for ClusterBridge {
    fn drop(&mut self) {
        self.stopChildren();
    }
}

impl ClusterBridge {
    fn stopChildren(&mut self) {
        for child in &mut self.localChildren {
            let _ = child.kill();
        }
        self.localChildren.clear();
        if let Some(mut t) = self.sshTunnel.take() {
            let _ = t.kill();
        }
    }

    pub fn spawn(eguiCtx: egui::Context, cfg: EndpointConfig) -> Self {
        let mut localChildren = Vec::new();
        let mut sshTunnel = None;
        Self::applyProcessMode(&cfg, &mut localChildren, &mut sshTunnel);

        let (cmdTx, cmdRx) = asyncMpsc::unbounded_channel();
        let (evtTx, evtRx) = mpsc::channel();

        let _ = std::thread::Builder::new()
            .name("ffClusterBridge".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(r) => r,
                    Err(_) => return,
                };
                rt.block_on(bridgeLoop(eguiCtx, cfg, cmdRx, evtTx));
            });

        Self {
            cmdTx,
            evtRx,
            localChildren,
            sshTunnel,
        }
    }

    fn applyProcessMode(
        cfg: &EndpointConfig,
        localChildren: &mut Vec<Child>,
        sshTunnel: &mut Option<Child>,
    ) {
        match cfg.mode {
            ConnectionMode::Local => {
                let enginePort = localLoopbackPort(&cfg.engineUrl);
                let computePort = localLoopbackPort(&cfg.computeUrl);
                let needEngine = enginePort.is_some_and(|p| !isPortOpen(p));
                let needCompute = computePort.is_some_and(|p| !isPortOpen(p));
                if needEngine {
                    let cPort = if needCompute { computePort.unwrap_or(0) } else { 0 };
                    if let Some(child) = spawnLocalEngine(enginePort.unwrap(), cPort, false) {
                        localChildren.push(child);
                    }
                } else if needCompute {
                    if let Some(child) = spawnLocalEngine(0, computePort.unwrap(), true) {
                        localChildren.push(child);
                    }
                }
            }
            ConnectionMode::RemoteSsh => {
                if let Some(ref target) = cfg.sshTarget {
                    *sshTunnel = spawnSshTunnel(target, cfg.enginePort);
                }
                if let Some(cPort) = localLoopbackPort(&cfg.computeUrl)
                    && !isPortOpen(cPort)
                    && let Some(child) = spawnLocalEngine(0, cPort, true)
                {
                    localChildren.push(child);
                }
            }
            ConnectionMode::RemoteLan => {}
        }
    }

    pub fn reconfigure(&mut self, cfg: EndpointConfig) {
        self.stopChildren();
        Self::applyProcessMode(&cfg, &mut self.localChildren, &mut self.sshTunnel);
        self.send(NetCmd::UpdateEndpoints(cfg));
    }

    pub fn send(&self, cmd: NetCmd) {
        let _ = self.cmdTx.send(cmd);
    }

    pub fn pollEvents(&self) -> Vec<NetEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.evtRx.try_recv() {
            out.push(ev);
        }
        out
    }
}

fn localLoopbackPort(url: &str) -> Option<u16> {
    let stripped = url
        .trim()
        .strip_prefix("http://")
        .or_else(|| url.trim().strip_prefix("https://"))?;
    let hostPort = stripped.split('/').next()?;
    let (host, portS) = hostPort.rsplit_once(':')?;
    if host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost") {
        portS.parse::<u16>().ok()
    } else {
        None
    }
}

fn isPortOpen(port: u16) -> bool {
    let addr: std::net::SocketAddr = ([127, 0, 0, 1], port).into();
    std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok()
}

fn findServerExe(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.is_file()).cloned()
}

fn spawnHidden(exe: &Path, args: &[&str]) -> Option<Child> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn().ok()
}

fn spawnSshTunnel(target: &str, enginePort: u16) -> Option<Child> {
    let fwdEngine = format!("{enginePort}:127.0.0.1:{enginePort}");
    let mut cmd = Command::new("ssh");
    cmd.args([
        "-N",
        "-o",
        "ExitOnForwardFailure=yes",
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "BatchMode=yes",
        "-L",
        &fwdEngine,
        target,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn().ok()
}

fn spawnLocalEngine(port: u16, computePort: u16, computeOnly: bool) -> Option<Child> {
    let exeDir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let bin = if cfg!(windows) { "freeFOAMEngine.exe" } else { "freeFOAMEngine" };
    let mut candidates = vec![exeDir.join(bin)];
    if let Some(distDir) = exeDir.parent() {
        candidates.push(distDir.join("engine").join(bin));
    }
    if let Some(root) = exeDir.parent().and_then(|p| p.parent()) {
        candidates.push(root.join("dist").join("engine").join(bin));
        candidates.push(root.join("build").join("engine").join("Release").join(bin));
        candidates.push(root.join("build").join("engine").join(bin));
        candidates.push(root.join("build").join("engine-linux").join(bin));
    }
    let path = findServerExe(&candidates)?;
    let portS = port.to_string();
    let computePortS = computePort.to_string();
    let pidS = std::process::id().to_string();
    let mut args = vec!["--host", "127.0.0.1", "--parent-pid", &pidS];
    if computeOnly {
        args.push("--compute-only");
        args.push("--compute-port");
        args.push(&computePortS);
    } else {
        args.push("--port");
        args.push(&portS);
        if computePort > 0 {
            args.push("--compute-port");
            args.push(&computePortS);
        } else {
            args.push("--no-compute");
        }
    }
    spawnHidden(&path, &args)
}

static STREAM_EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
static LAST_STREAM_REPAINT_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn emit(ctx: &egui::Context, tx: &Sender<NetEvent>, ev: NetEvent) {
    let _ = tx.send(ev);
    ctx.request_repaint();
}

fn emitCoalesced(ctx: &egui::Context, tx: &Sender<NetEvent>, ev: NetEvent) {
    let _ = tx.send(ev);
    let nowMs = STREAM_EPOCH
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64;
    let prev = LAST_STREAM_REPAINT_MS.load(std::sync::atomic::Ordering::Relaxed);
    if nowMs.saturating_sub(prev) >= 50
        && LAST_STREAM_REPAINT_MS
            .compare_exchange(
                prev,
                nowMs,
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
            )
            .is_ok()
    {
        ctx.request_repaint();
    } else {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
}

fn httpToWs(base: &str, path: &str) -> String {
    let trimmed = base.trim_end_matches('/');
    if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}{path}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}{path}")
    } else {
        format!("ws://{trimmed}{path}")
    }
}

fn authPost(client: &reqwest::Client, url: &str, token: &str) -> reqwest::RequestBuilder {
    let rb = client.post(url);
    if token.is_empty() {
        rb
    } else {
        rb.header("X-FreeFOAM-Token", token)
    }
}

async fn uploadIfRemote(
    client: &reqwest::Client,
    engineUrl: &str,
    token: &str,
    remote: bool,
    endpoint: &str,
    path: &str,
) -> Result<String, String> {
    if !remote {
        return Ok(path.to_string());
    }
    let p = Path::new(path);
    if !p.is_file() {
        return Ok(path.to_string());
    }
    let data = tokio::fs::read(p)
        .await
        .map_err(|e| format!("read local file '{path}': {e}"))?;
    let fname = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("upload.bin");
    let url = format!("{}{}", engineUrl.trim_end_matches('/'), endpoint);
    let resp = authPost(client, &url, token)
        .header("X-File-Name", fname)
        .body(data)
        .send()
        .await
        .map_err(|e| format!("upload to {url}: {e}"))?;
    let status = resp.status();
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("upload read error: {e}"))?;
    if !bytes.is_empty()
        && let Ok(reply) = decodeEngineRpcResponse(&bytes)
    {
        if reply.ok && !reply.savedPath.is_empty() {
            return Ok(reply.savedPath);
        }
        return Err(format!("upload failed: {}", reply.errorMsg));
    }
    Err(format!(
        "upload failed (HTTP {}): {}",
        status.as_u16(),
        String::from_utf8_lossy(&bytes)
    ))
}

async fn sendEngineRpc(
    client: &reqwest::Client,
    base: &str,
    tok: &str,
    req: &EngineRpcRequestSpec,
) -> Result<EngineRpcReply, String> {
    let url = format!("{}/api/engine/rpc", base.trim_end_matches('/'));
    let resp = authPost(client, &url, tok)
        .header("Content-Type", "application/octet-stream")
        .body(encodeEngineRpcRequest(req))
        .send()
        .await
        .map_err(|e| format!("freeFOAMEngine unreachable ({url}): {e}"))?;
    let status = resp.status();
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Engine RPC read error: {e}"))?;
    if !bytes.is_empty()
        && let Ok(reply) = decodeEngineRpcResponse(&bytes)
    {
        return Ok(reply);
    }
    Err(format!(
        "Engine RPC decode error (HTTP {}): {}",
        status.as_u16(),
        String::from_utf8_lossy(&bytes)
    ))
}

async fn sendComputeRpc(
    client: &reqwest::Client,
    base: &str,
    req: &ComputeRpcRequestSpec,
) -> Result<ComputeRpcReply, String> {
    let url = format!("{}/api/compute/rpc", base.trim_end_matches('/'));
    let resp = client
        .post(&url)
        .header("Content-Type", "application/octet-stream")
        .body(encodeComputeRpcRequest(req))
        .send()
        .await
        .map_err(|e| format!("freeFOAMCompute unreachable ({url}): {e}"))?;
    let status = resp.status();
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Compute RPC read error: {e}"))?;
    if !bytes.is_empty()
        && let Ok(reply) = decodeComputeRpcResponse(&bytes)
    {
        return Ok(reply);
    }
    Err(format!(
        "Compute RPC decode error (HTTP {}): {}",
        status.as_u16(),
        String::from_utf8_lossy(&bytes)
    ))
}

async fn bridgeLoop(
    ctx: egui::Context,
    mut cfg: EndpointConfig,
    mut cmdRx: asyncMpsc::UnboundedReceiver<NetCmd>,
    evtTx: Sender<NetEvent>,
) {
    let mut httpBuilder = reqwest::Client::builder()
        .timeout(Duration::from_secs(600))
        .tcp_nodelay(true)
        .pool_idle_timeout(Duration::from_secs(300))
        .pool_max_idle_per_host(8);
    let mut healthBuilder = reqwest::Client::builder()
        .timeout(Duration::from_millis(900))
        .tcp_nodelay(true)
        .pool_idle_timeout(Duration::from_secs(300))
        .pool_max_idle_per_host(8);
    if cfg.mode == ConnectionMode::Local {
        httpBuilder = httpBuilder.no_proxy();
        healthBuilder = healthBuilder.no_proxy();
    }
    let http = httpBuilder
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let healthClient = healthBuilder
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let mut ptyInTx: Option<asyncMpsc::UnboundedSender<Vec<u8>>> = None;
    let mut ptyTask: Option<tokio::task::JoinHandle<()>> = None;
    let mut telTask: Option<tokio::task::JoinHandle<()>> = None;
    let mut lastComputeOk = false;
    let mut consecutiveEngineDown: u8 = 0;
    let mut lastEngineRestart: Option<std::time::Instant> = None;
    let mut watchdogChildren: Vec<Child> = Vec::new();
    let cadBarrierGen = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let mut nextCadReqGen: u64 = 1;
    let (cadTx, mut cadRx) = asyncMpsc::unbounded_channel::<CadQueueItem>();
    {
        let cadBarrierC = cadBarrierGen.clone();
        tokio::spawn(async move {
            let mut pendingNext: Option<CadQueueItem> = None;
            loop {
                let item = match pendingNext.take() {
                    Some(x) => x,
                    None => match cadRx.recv().await {
                        Some(x) => x,
                        None => break,
                    },
                };
                match item {
                    CadQueueItem::Import { reqGen, base, tok, remote, req, ctx, tx } => {
                        let _ = reqGen;
                        let append = req.importMode.eq_ignore_ascii_case("append");
                        let cacheDir = if remote { String::new() } else { req.cacheDir };
                        let mut resolved = Vec::with_capacity(req.paths.len());
                        let mut failed = false;
                        for p in &req.paths {
                            match uploadIfRemote(&req.client, &base, &tok, remote, "/api/cad/upload", p).await {
                                Ok(rp) => resolved.push(rp),
                                Err(e) => {
                                    emit(&ctx, &tx, NetEvent::CadError(e));
                                    failed = true;
                                    break;
                                }
                            }
                        }
                        if failed {
                            continue;
                        }
                        let payload = encodeCadRpcRequest(&CadRpcRequestSpec {
                            kind: CadRpcKindSpec::Import,
                            opCode: CadOpCodeSpec::None,
                            livePhase: LivePhaseSpec::None,
                            cacheDir,
                            chainHash: String::new(),
                            paths: resolved,
                            importOpts: Some(CadImportOptsSpec {
                                unitMode: req.unitMode,
                                scale: req.scale,
                                tessAngleDeg: req.tessAngleDeg,
                                featureAngleDeg: req.featureAngleDeg,
                                keepStlSolids: req.keepStlSolids,
                                originMode: req.originMode,
                                importMode: req.importMode,
                                clearCache: req.clearCache,
                            }),
                            params: None,
                        });
                        match sendCadRpc(&req.client, &base, &tok, payload).await {
                            Ok(reply) if reply.ok => match CadmChunk::decode(&reply.cadmBytes) {
                                Ok(chunk) => emit(&ctx, &tx, NetEvent::CadmLoaded {
                                    name: req.displayName,
                                    chunk,
                                    sourceHash: (!reply.sourceHash.is_empty()).then_some(reply.sourceHash),
                                    chainHash: (!reply.chainHash.is_empty()).then_some(reply.chainHash),
                                    patchNames: reply.patchNames,
                                    stlInfo: (!reply.stlInfo.is_empty()).then_some(reply.stlInfo),
                                    cadMeta: Some(reply.meta),
                                    append,
                                }),
                                Err(e) => emit(&ctx, &tx, NetEvent::CadError(format!("CADM decode error: {e}"))),
                            },
                            Ok(reply) => emit(&ctx, &tx, NetEvent::CadError(format!("freeFOAMEngine import rejected: {}", reply.errorMsg))),
                            Err(e) => emit(&ctx, &tx, NetEvent::CadError(e)),
                        }
                    }
                    CadQueueItem::Op { client, base, tok, opCode, payload, ctx, tx } => {
                        handleCadOpRpc(&client, &base, &tok, opCode, payload, &ctx, &tx).await;
                    }
                    CadQueueItem::LiveOp { mut reqGen, mut client, mut base, mut tok, mut opCode, phase, mut payload, mut ctx, mut tx } => {
                        if phase == LivePhaseSpec::Update {
                            while let Ok(next) = cadRx.try_recv() {
                                if let CadQueueItem::LiveOp {
                                    reqGen: ng,
                                    client: nc,
                                    base: nb,
                                    tok: nt,
                                    opCode: no,
                                    phase: LivePhaseSpec::Update,
                                    payload: np,
                                    ctx: nctx,
                                    tx: ntx,
                                } = next
                                {
                                    reqGen = ng;
                                    client = nc;
                                    base = nb;
                                    tok = nt;
                                    opCode = no;
                                    payload = np;
                                    ctx = nctx;
                                    tx = ntx;
                                } else {
                                    pendingNext = Some(next);
                                    break;
                                }
                            }
                            if reqGen < cadBarrierC.load(std::sync::atomic::Ordering::Acquire) {
                                emit(&ctx, &tx, NetEvent::CadLiveError {
                                    opCode,
                                    phase,
                                    message: "superseded".into(),
                                });
                                continue;
                            }
                        }
                        match sendCadRpc(&client, &base, &tok, payload).await {
                            Ok(reply) if reply.ok => {
                                if phase == LivePhaseSpec::Update
                                    && reqGen < cadBarrierC.load(std::sync::atomic::Ordering::Acquire)
                                {
                                    emit(&ctx, &tx, NetEvent::CadLiveError {
                                        opCode,
                                        phase,
                                        message: "superseded".into(),
                                    });
                                    continue;
                                }
                                let chainHash = (!reply.chainHash.is_empty()).then_some(reply.chainHash);
                                if !reply.cadmBytes.is_empty() {
                                    match CadmChunk::decode(&reply.cadmBytes) {
                                        Ok(chunk) => emit(&ctx, &tx, NetEvent::CadLiveUpdated {
                                            opCode,
                                            phase,
                                            chunk: Some(chunk),
                                            chainHash,
                                            cadMeta: Some(reply.meta),
                                        }),
                                        Err(e) => emit(&ctx, &tx, NetEvent::CadLiveError {
                                            opCode,
                                            phase,
                                            message: format!("CADM decode error: {e}"),
                                        }),
                                    }
                                } else {
                                    emit(&ctx, &tx, NetEvent::CadLiveUpdated {
                                        opCode,
                                        phase,
                                        chunk: None,
                                        chainHash,
                                        cadMeta: Some(reply.meta),
                                    });
                                }
                            }
                            Ok(reply) => emit(&ctx, &tx, NetEvent::CadLiveError {
                                opCode,
                                phase,
                                message: reply.errorMsg,
                            }),
                            Err(e) => emit(&ctx, &tx, NetEvent::CadLiveError {
                                opCode,
                                phase,
                                message: e,
                            }),
                        }
                    }
                    CadQueueItem::LoadCache { client, base, tok, chainHash, restoreName, payload, ctx, tx } => {
                        match sendCadRpc(&client, &base, &tok, payload).await {
                            Ok(reply) if reply.ok => {
                                if let Some(name) = restoreName {
                                    match CadmChunk::decode(&reply.cadmBytes) {
                                        Ok(chunk) => emit(&ctx, &tx, NetEvent::CadmRestored {
                                            name,
                                            chunk,
                                            chainHash,
                                            cadMeta: Some(reply.meta),
                                        }),
                                        Err(e) => emit(&ctx, &tx, NetEvent::CadError(format!("Rollback CADM decode failed ({chainHash}): {e}"))),
                                    }
                                } else {
                                    emit(&ctx, &tx, NetEvent::CadCacheSynced {
                                        chainHash,
                                        cadMeta: Some(reply.meta),
                                    });
                                }
                            }
                            Ok(reply) if restoreName.is_some() => {
                                emit(&ctx, &tx, NetEvent::CadError(format!("Rollback cache miss ({chainHash}): {}", reply.errorMsg)));
                            }
                            Err(e) if restoreName.is_some() => {
                                emit(&ctx, &tx, NetEvent::CadError(format!("Rollback request failed ({chainHash}): {e}")));
                            }
                            _ => {}
                        }
                    }
                }
            }
        });
    }

    let mut tick = tokio::time::interval(Duration::from_secs(2));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        let activeSshTarget = if cfg.mode == ConnectionMode::RemoteSsh {
            cfg.sshTarget.clone()
        } else {
            None
        };
        tokio::select! {
            _ = tick.tick() => {
                let engineHealth = match healthClient
                    .get(format!("{}/api/health", cfg.engineUrl.trim_end_matches('/')))
                    .send()
                    .await
                {
                    Ok(r) if r.status().is_success() => r
                        .bytes()
                        .await
                        .ok()
                        .and_then(|b| decodeEngineRpcResponse(&b).ok()),
                    _ => None,
                };

                let compOk = healthClient
                    .get(format!("{}/api/health", cfg.computeUrl.trim_end_matches('/')))
                    .send()
                    .await
                    .is_ok_and(|r| r.status().is_success());

                emit(&ctx, &evtTx, NetEvent::Health {
                    cadConnected: engineHealth.is_some(),
                    computeConnected: compOk,
                    vtkEnabled: engineHealth.as_ref().is_some_and(|h| h.vtkEnabled),
                    vtkParallel: engineHealth.as_ref().is_some_and(|h| h.vtkParallel),
                    smpThreads: engineHealth.as_ref().map_or(0, |h| h.smpThreads),
                    maxThreads: engineHealth.as_ref().map_or(0, |h| h.maxThreads),
                    hasEngineMesh: engineHealth.as_ref().is_some_and(|h| h.hasMesh),
                    engineMeshCells: engineHealth.as_ref().map_or(0, |h| h.meshCells),
                });

                if engineHealth.is_some() {
                    consecutiveEngineDown = 0;
                } else if cfg.mode == ConnectionMode::Local {
                    consecutiveEngineDown = consecutiveEngineDown.saturating_add(1);
                    let cooldownOk = lastEngineRestart
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(8));
                    if consecutiveEngineDown >= 2
                        && cooldownOk
                        && let Some(ePort) = localLoopbackPort(&cfg.engineUrl)
                        && !isPortOpen(ePort)
                    {
                        lastEngineRestart = Some(std::time::Instant::now());
                        consecutiveEngineDown = 0;
                        let cPort = localLoopbackPort(&cfg.computeUrl)
                            .filter(|&p| !isPortOpen(p))
                            .unwrap_or(0);
                        for ch in &mut watchdogChildren {
                            let _ = ch.try_wait();
                        }
                        watchdogChildren.retain(|_| false);
                        if let Some(child) = spawnLocalEngine(ePort, cPort, false) {
                            watchdogChildren.push(child);
                            emit(
                                &ctx,
                                &evtTx,
                                NetEvent::CadError(
                                    "[Engine] freeFOAMEngine stopped responding and was restarted automatically."
                                        .to_string(),
                                ),
                            );
                        }
                    }
                }

                let ptyDead = ptyTask.as_ref().is_none_or(|h| h.is_finished());
                if compOk && ptyDead {
                    let (tx, handle) = spawnPtyWs(
                        &cfg.computeUrl,
                        &cfg.wslDistro,
                        activeSshTarget.as_deref(),
                        ctx.clone(),
                        evtTx.clone(),
                    );
                    ptyInTx = Some(tx);
                    ptyTask = Some(handle);
                } else if !compOk && lastComputeOk {
                    if let Some(h) = ptyTask.take() { h.abort(); }
                    ptyInTx = None;
                }

                let telDead = telTask.as_ref().is_none_or(|h| h.is_finished());
                if compOk && telDead {
                    telTask = Some(spawnTelemetryWs(&cfg.computeUrl, ctx.clone(), evtTx.clone()));
                } else if !compOk && lastComputeOk {
                    if let Some(h) = telTask.take() { h.abort(); }
                }

                lastComputeOk = compOk;
            }

            Some(cmd) = cmdRx.recv() => {
                match cmd {
                    NetCmd::UpdateEndpoints(next) => {
                        let compChanged = next.mode != cfg.mode
                            || next.computeUrl != cfg.computeUrl
                            || next.wslDistro != cfg.wslDistro
                            || next.sshTarget != cfg.sshTarget;
                        cfg = next;
                        if compChanged {
                            if let Some(h) = ptyTask.take() { h.abort(); }
                            if let Some(h) = telTask.take() { h.abort(); }
                            ptyInTx = None;
                        }
                    }
                    NetCmd::SetEngineConfig { threads, idleUnloadMin } => {
                        let base = cfg.engineUrl.clone();
                        let client = http.clone();
                        let tok = cfg.token.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = EngineRpcRequestSpec {
                                kind: EngineRpcKindSpec::Config,
                                threads: threads.map_or(-1, |t| t as i32),
                                idleUnloadMin: idleUnloadMin.map_or(-1, |m| m as i32),
                                ..EngineRpcRequestSpec::default()
                            };
                            if let Ok(reply) = sendEngineRpc(&client, &base, &tok, &req).await
                                && reply.ok
                            {
                                emit(
                                    &ctxC,
                                    &txC,
                                    NetEvent::Notice(format!(
                                        "[freeFOAMEngine] config updated: threads={}/{} idle={}m",
                                        reply.smpThreads, reply.maxThreads, reply.idleUnloadMin
                                    )),
                                );
                            }
                        });
                    }
                    NetCmd::PtyCommand(line) => {
                        if let Some(ref tx) = ptyInTx {
                            let msg = encodePtyClientFrame(&PtyClientFrame::Line(line));
                            if tx.send(msg).is_err() {
                                emit(&ctx, &evtTx, NetEvent::Notice("Compute PTY disconnected.".into()));
                            }
                        } else {
                            emit(&ctx, &evtTx, NetEvent::Notice(format!("Compute PTY offline ({}).", cfg.computeUrl)));
                        }
                    }
                    NetCmd::PtyInput(data) => {
                        if let Some(ref tx) = ptyInTx {
                            let _ = tx.send(encodePtyClientFrame(&PtyClientFrame::Input(data)));
                        }
                    }
                    NetCmd::PtyResize { cols, rows } => {
                        if let Some(ref tx) = ptyInTx {
                            let _ = tx.send(encodePtyClientFrame(&PtyClientFrame::Resize { cols, rows }));
                        }
                    }
                    NetCmd::PtyCtrlC => {
                        if let Some(ref tx) = ptyInTx {
                            let _ = tx.send(encodePtyClientFrame(&PtyClientFrame::CtrlC));
                        }
                    }
                    NetCmd::CadProbe { paths } => {
                        let base = cfg.engineUrl.clone();
                        let tok = cfg.token.clone();
                        let remote = cfg.mode.isRemote();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let mut resolved = Vec::with_capacity(paths.len());
                            for p in &paths {
                                match uploadIfRemote(&client, &base, &tok, remote, "/api/cad/upload", p).await {
                                    Ok(rp) => resolved.push(rp),
                                    Err(e) => {
                                        emit(&ctxC, &txC, NetEvent::CadProbed(Err(e)));
                                        return;
                                    }
                                }
                            }
                            let payload = encodeCadRpcRequest(&CadRpcRequestSpec {
                                kind: CadRpcKindSpec::Probe,
                                opCode: CadOpCodeSpec::None,
                                livePhase: LivePhaseSpec::None,
                                cacheDir: String::new(),
                                chainHash: String::new(),
                                paths: resolved,
                                importOpts: None,
                                params: None,
                            });
                            match sendCadRpc(&client, &base, &tok, payload).await {
                                Ok(reply) if reply.ok => {
                                    if let Some(info) = reply.probe {
                                        emit(&ctxC, &txC, NetEvent::CadProbed(Ok(info)));
                                    } else {
                                        emit(&ctxC, &txC, NetEvent::CadProbed(Err("Empty probe payload".into())));
                                    }
                                }
                                Ok(reply) => {
                                    emit(&ctxC, &txC, NetEvent::CadProbed(Err(format!("freeFOAMEngine probe failed: {}", reply.errorMsg))));
                                }
                                Err(e) => {
                                    emit(&ctxC, &txC, NetEvent::CadProbed(Err(e)));
                                }
                            }
                        });
                    }
                    NetCmd::CadImport(req) => {
                        let reqGen = nextCadReqGen;
                        nextCadReqGen += 1;
                        cadBarrierGen.store(reqGen, std::sync::atomic::Ordering::Release);
                        let _ = cadTx.send(CadQueueItem::Import {
                            reqGen,
                            base: cfg.engineUrl.clone(),
                            tok: cfg.token.clone(),
                            remote: cfg.mode.isRemote(),
                            req: CadImportQueued {
                                client: http.clone(),
                                paths: req.paths,
                                displayName: req.displayName,
                                cacheDir: req.cacheDir,
                                unitMode: req.unitMode,
                                scale: req.scale,
                                tessAngleDeg: req.tessAngleDeg,
                                featureAngleDeg: req.featureAngleDeg,
                                keepStlSolids: req.keepStlSolids,
                                originMode: req.originMode,
                                importMode: req.importMode,
                                clearCache: req.clearCache,
                            },
                            ctx: ctx.clone(),
                            tx: evtTx.clone(),
                        });
                    }
                    NetCmd::CadOperation { opCode, params, cacheDir } => {
                        let cacheDir = if cfg.mode.isRemote() { String::new() } else { cacheDir };
                        let payload = encodeCadRpcRequest(&CadRpcRequestSpec {
                            kind: CadRpcKindSpec::Op,
                            opCode,
                            livePhase: LivePhaseSpec::None,
                            cacheDir,
                            chainHash: String::new(),
                            paths: Vec::new(),
                            importOpts: None,
                            params: Some(params),
                        });
                        if opCode != CadOpCodeSpec::QueryHandleFrame {
                            let reqGen = nextCadReqGen;
                            nextCadReqGen += 1;
                            cadBarrierGen.store(reqGen, std::sync::atomic::Ordering::Release);
                        }
                        let _ = cadTx.send(CadQueueItem::Op {
                            client: http.clone(),
                            base: cfg.engineUrl.clone(),
                            tok: cfg.token.clone(),
                            opCode,
                            payload,
                            ctx: ctx.clone(),
                            tx: evtTx.clone(),
                        });
                    }
                    NetCmd::CadOperationRaw { opCode, reqBytes } => {
                        if opCode != CadOpCodeSpec::QueryHandleFrame {
                            let reqGen = nextCadReqGen;
                            nextCadReqGen += 1;
                            cadBarrierGen.store(reqGen, std::sync::atomic::Ordering::Release);
                        }
                        let _ = cadTx.send(CadQueueItem::Op {
                            client: http.clone(),
                            base: cfg.engineUrl.clone(),
                            tok: cfg.token.clone(),
                            opCode,
                            payload: reqBytes,
                            ctx: ctx.clone(),
                            tx: evtTx.clone(),
                        });
                    }
                    NetCmd::ExportMeshingStl {
                        path,
                        angleDeg,
                        patchSpec,
                        hiddenBodies,
                        sigHex,
                        metaPath,
                    } => {
                        let base = cfg.engineUrl.clone();
                        let tok = cfg.token.clone();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        let mut params = CadOpParamsSpec::default();
                        params.path = path;
                        params.angleDeg = Some(angleDeg);
                        params.label = patchSpec;
                        params.faceIds = hiddenBodies;
                        params.stlSigHex = sigHex.clone();
                        let payload = encodeCadRpcRequest(&CadRpcRequestSpec {
                            kind: CadRpcKindSpec::Op,
                            opCode: CadOpCodeSpec::ExportCad,
                            livePhase: LivePhaseSpec::None,
                            cacheDir: String::new(),
                            chainHash: String::new(),
                            paths: Vec::new(),
                            importOpts: None,
                            params: Some(params),
                        });
                        tokio::spawn(async move {
                            let res = match sendCadRpc(&client, &base, &tok, payload).await {
                                Ok(reply) if reply.ok => Ok((reply.meta.note, sigHex, metaPath)),
                                Ok(reply) => Err(reply.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::MeshingStlExported(res));
                        });
                    }
                    NetCmd::ListActiveProcesses { distro } => {
                        let base = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::ListActiveProcesses,
                                distro: distro.unwrap_or_default(),
                                sshTarget,
                                ..ComputeRpcRequestSpec::default()
                            };
                            let res = match sendComputeRpc(&client, &base, &req).await {
                                Ok(reply) if reply.ok => Ok((
                                    reply.processes,
                                    reply.totalHostRamMb,
                                    reply.totalWslRamMb,
                                    reply.totalWslCpuPct,
                                )),
                                Ok(reply) => Err(reply.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::ActiveProcessesLoaded(res));
                        });
                    }
                    NetCmd::KillProcessGroup {
                        distro,
                        targetPgid,
                        forceKill,
                    } => {
                        let base = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::KillProcessGroup,
                                distro: distro.unwrap_or_default(),
                                sshTarget,
                                targetPgid,
                                forceKill,
                                ..ComputeRpcRequestSpec::default()
                            };
                            let res = match sendComputeRpc(&client, &base, &req).await {
                                Ok(reply) if reply.ok => Ok(reply.jobStopped),
                                Ok(reply) => Err(reply.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::ProcessGroupKilled(res));
                        });
                    }
                    NetCmd::CadLiveOp { phase, opCode, params, cacheDir } => {
                        let cacheDir = if cfg.mode.isRemote() { String::new() } else { cacheDir };
                        let reqGen = nextCadReqGen;
                        nextCadReqGen += 1;
                        if phase == LivePhaseSpec::Abort || phase == LivePhaseSpec::Commit {
                            cadBarrierGen.store(reqGen, std::sync::atomic::Ordering::Release);
                        }
                        let payload = encodeCadRpcRequest(&CadRpcRequestSpec {
                            kind: CadRpcKindSpec::LiveOp,
                            opCode,
                            livePhase: phase,
                            cacheDir,
                            chainHash: String::new(),
                            paths: Vec::new(),
                            importOpts: None,
                            params: Some(params),
                        });
                        let _ = cadTx.send(CadQueueItem::LiveOp {
                            reqGen,
                            client: http.clone(),
                            base: cfg.engineUrl.clone(),
                            tok: cfg.token.clone(),
                            opCode,
                            phase,
                            payload,
                            ctx: ctx.clone(),
                            tx: evtTx.clone(),
                        });
                    }
                    NetCmd::CadLoadCache { cacheDir, chainHash, restoreName } => {
                        let cacheDir = if cfg.mode.isRemote() { String::new() } else { cacheDir };
                        let reqGen = nextCadReqGen;
                        nextCadReqGen += 1;
                        cadBarrierGen.store(reqGen, std::sync::atomic::Ordering::Release);
                        let payload = encodeCadRpcRequest(&CadRpcRequestSpec {
                            kind: CadRpcKindSpec::LoadCache,
                            opCode: CadOpCodeSpec::None,
                            livePhase: LivePhaseSpec::None,
                            cacheDir,
                            chainHash: chainHash.clone(),
                            paths: Vec::new(),
                            importOpts: None,
                            params: None,
                        });
                        let _ = cadTx.send(CadQueueItem::LoadCache {
                            client: http.clone(),
                            base: cfg.engineUrl.clone(),
                            tok: cfg.token.clone(),
                            chainHash,
                            restoreName,
                            payload,
                            ctx: ctx.clone(),
                            tx: evtTx.clone(),
                        });
                    }
                    NetCmd::MeshLoad { path, caseType } => {
                        let base = cfg.engineUrl.clone();
                        let tok = cfg.token.clone();
                        let remote = cfg.mode.isRemote();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let resolved = match uploadIfRemote(&client, &base, &tok, remote, "/api/mesh/upload", &path).await {
                                Ok(rp) => rp,
                                Err(e) => {
                                    emit(&ctxC, &txC, NetEvent::MeshLoadError(e));
                                    return;
                                }
                            };
                            let req = EngineRpcRequestSpec {
                                kind: EngineRpcKindSpec::MeshLoad,
                                path: resolved,
                                caseType,
                                ..EngineRpcRequestSpec::default()
                            };
                            match sendEngineRpc(&client, &base, &tok, &req).await {
                                Ok(reply) if reply.ok => match CadmChunk::decode(&reply.cadmBytes) {
                                    Ok(chunk) => emit(&ctxC, &txC, NetEvent::MeshLoaded {
                                        chunk,
                                        stats: reply.meshStats,
                                    }),
                                    Err(e) => emit(&ctxC, &txC, NetEvent::MeshLoadError(format!("Mesh CADM decode error: {e}"))),
                                },
                                Ok(reply) => emit(&ctxC, &txC, NetEvent::MeshLoadError(format!("freeFOAMEngine mesh load failed: {}", reply.errorMsg))),
                                Err(e) => emit(&ctxC, &txC, NetEvent::MeshLoadError(e)),
                            }
                        });
                    }
                    NetCmd::MeshSectionSlice { planes, sliceGen, crinkle } => {
                        let base = cfg.engineUrl.clone();
                        let tok = cfg.token.clone();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let first = planes.first().copied();
                            let req = EngineRpcRequestSpec {
                                kind: if crinkle {
                                    EngineRpcKindSpec::MeshCrinkleSlice
                                } else {
                                    EngineRpcKindSpec::MeshSlice
                                },
                                origin: first.map(|p| p.origin),
                                normal: first.map(|p| p.normal),
                                flip: first.map(|p| p.flip).unwrap_or(false),
                                sliceGen,
                                planes,
                                ..EngineRpcRequestSpec::default()
                            };
                            match sendEngineRpc(&client, &base, &tok, &req).await {
                                Ok(reply) if reply.ok && reply.skippedStale => {
                                    emit(
                                        &ctxC,
                                        &txC,
                                        NetEvent::MeshSliceLoaded {
                                            chunk: None,
                                            crinkle,
                                            sliceGen,
                                            skippedStale: true,
                                        },
                                    );
                                }
                                Ok(reply) if reply.ok => {
                                    let chunk = (!reply.cadmBytes.is_empty())
                                        .then(|| CadmChunk::decode(&reply.cadmBytes).ok())
                                        .flatten();
                                    emit(
                                        &ctxC,
                                        &txC,
                                        NetEvent::MeshSliceLoaded {
                                            chunk,
                                            crinkle,
                                            sliceGen,
                                            skippedStale: false,
                                        },
                                    );
                                }
                                Ok(reply) => {
                                    if !reply.errorMsg.is_empty() {
                                        emit(
                                            &ctxC,
                                            &txC,
                                            NetEvent::CadError(format!("[VTK] {}", reply.errorMsg)),
                                        );
                                    }
                                    emit(
                                        &ctxC,
                                        &txC,
                                        NetEvent::MeshSliceLoaded {
                                            chunk: None,
                                            crinkle,
                                            sliceGen,
                                            skippedStale: false,
                                        },
                                    );
                                }
                                Err(err) => {
                                    emit(
                                        &ctxC,
                                        &txC,
                                        NetEvent::CadError(format!("[VTK] {err}")),
                                    );
                                    emit(
                                        &ctxC,
                                        &txC,
                                        NetEvent::MeshSliceLoaded {
                                            chunk: None,
                                            crinkle,
                                            sliceGen,
                                            skippedStale: false,
                                        },
                                    );
                                }
                            }
                        });
                    }
                    NetCmd::MeshQuality { metric, threshold } => {
                        let base = cfg.engineUrl.clone();
                        let tok = cfg.token.clone();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = EngineRpcRequestSpec {
                                kind: EngineRpcKindSpec::MeshQuality,
                                metric,
                                threshold,
                                ..EngineRpcRequestSpec::default()
                            };
                            match sendEngineRpc(&client, &base, &tok, &req).await {
                                Ok(reply) if reply.ok => match CadmChunk::decode(&reply.cadmBytes) {
                                    Ok(chunk) => emit(&ctxC, &txC, NetEvent::MeshQualityLoaded {
                                        chunk,
                                        stats: reply.qualityStats,
                                    }),
                                    Err(e) => emit(&ctxC, &txC, NetEvent::CadError(format!("Mesh quality CADM decode error: {e}"))),
                                },
                                Ok(reply) => emit(&ctxC, &txC, NetEvent::CadError(format!("Mesh quality failed: {}", reply.errorMsg))),
                                Err(e) => emit(&ctxC, &txC, NetEvent::CadError(format!("Mesh quality error: {e}"))),
                            }
                        });
                    }
                    NetCmd::MeshUnload => {
                        let base = cfg.engineUrl.clone();
                        let tok = cfg.token.clone();
                        let client = http.clone();
                        tokio::spawn(async move {
                            let req = EngineRpcRequestSpec {
                                kind: EngineRpcKindSpec::MeshUnload,
                                ..EngineRpcRequestSpec::default()
                            };
                            let _ = sendEngineRpc(&client, &base, &tok, &req).await;
                        });
                    }
                    NetCmd::RunJob { command, caseDir, distro } => {
                        let base = cfg.computeUrl.clone();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        let sshTarget = activeSshTarget.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::JobRun,
                                command: command.clone(),
                                caseDir: caseDir.unwrap_or_default(),
                                distro: distro.unwrap_or_default(),
                                sshTarget: sshTarget.unwrap_or_default(),
                                ..ComputeRpcRequestSpec::default()
                            };
                            match sendComputeRpc(&client, &base, &req).await {
                                Ok(reply) if reply.ok => {
                                    emit(&ctxC, &txC, NetEvent::JobState(true));
                                    emit(&ctxC, &txC, NetEvent::Notice(format!("Job started: {command}")));
                                }
                                Ok(reply) => {
                                    emit(&ctxC, &txC, NetEvent::JobState(false));
                                    emit(&ctxC, &txC, NetEvent::Notice(format!("Job rejected: {}", reply.errorMsg)));
                                }
                                Err(e) => {
                                    emit(&ctxC, &txC, NetEvent::JobState(false));
                                    emit(&ctxC, &txC, NetEvent::Notice(e));
                                }
                            }
                        });
                    }
                    NetCmd::StopJob => {
                        let base = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::JobStop,
                                sshTarget,
                                ..ComputeRpcRequestSpec::default()
                            };
                            match sendComputeRpc(&client, &base, &req).await {
                                Ok(_) => {
                                    emit(&ctxC, &txC, NetEvent::JobState(false));
                                    emit(&ctxC, &txC, NetEvent::Notice("Job termination requested.".into()));
                                }
                                Err(e) => emit(&ctxC, &txC, NetEvent::Notice(format!("Stop job failed: {e}"))),
                            }
                        });
                    }
                    NetCmd::DiscoverOpenFoamSolvers => {
                        let base = cfg.computeUrl.clone();
                        let distro = cfg.wslDistro.trim().to_string();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::WslSolvers,
                                distro,
                                sshTarget,
                                ..ComputeRpcRequestSpec::default()
                            };
                            let (names, installs, capabilities) = match sendComputeRpc(&client, &base, &req).await {
                                Ok(reply) if reply.ok => (reply.solvers, reply.installs, reply.capabilities),
                                _ => (Vec::new(), Vec::new(), OpenFoamCapabilities::default()),
                            };
                            emit(
                                &ctxC,
                                &txC,
                                NetEvent::DiscoveredSolvers {
                                    solvers: names,
                                    installs,
                                    capabilities,
                                },
                            );
                        });
                    }
                    NetCmd::RemoteCaseCreate(payload) => {
                        let base = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let decStr = match payload.setup.decomposeMethod {
                                freeFOAMProtocol::DecomposeMethod::Scotch => "scotch",
                                freeFOAMProtocol::DecomposeMethod::Hierarchical => "hierarchical",
                                freeFOAMProtocol::DecomposeMethod::Simple => "simple",
                            };
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::CaseCreate,
                                distro: payload.distro.clone().unwrap_or_default(),
                                sshTarget,
                                createSpec: Some(CaseCreateSpecDto {
                                    caseName: payload.caseName,
                                    parentDir: payload.parentDir.unwrap_or_default(),
                                    mode: payload.mode,
                                    tutorialRelPath: payload.tutorialRelPath.unwrap_or_default(),
                                    solverId: payload.setup.solverId,
                                    turbulenceId: payload.setup.turbulenceId,
                                    materialId: payload.setup.materialId,
                                    nProcs: payload.setup.nProcs.max(1) as u32,
                                    decomposeMethod: decStr.into(),
                                    decomposeDivisions: payload.setup.decomposeDivisions.unwrap_or([2, 1, 1]),
                                    endTime: payload.setup.endTime,
                                    deltaT: payload.setup.deltaT,
                                    writeInterval: payload.setup.writeInterval,
                                    operatingTempK: payload.setup.operatingTempK,
                                    gravity: payload.setup.gravity,
                                }),
                                ..ComputeRpcRequestSpec::default()
                            };
                            let res = match sendComputeRpc(&client, &base, &req).await {
                                Ok(reply) if reply.ok => Ok((reply.caseDir, reply.filesWritten)),
                                Ok(reply) => Err(reply.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::RemoteCaseCreated(res));
                        });
                    }
                    NetCmd::RemoteCaseList { root } => {
                        let base = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::CaseList,
                                sshTarget,
                                root: root.unwrap_or_default(),
                                ..ComputeRpcRequestSpec::default()
                            };
                            let res = match sendComputeRpc(&client, &base, &req).await {
                                Ok(reply) if reply.ok => Ok((reply.root, reply.cases)),
                                Ok(reply) => Err(reply.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::RemoteCaseListed(res));
                        });
                    }
                    NetCmd::RemoteCaseTutorials { distro } => {
                        let base = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::CaseTutorials,
                                distro: distro.unwrap_or_default(),
                                sshTarget,
                                ..ComputeRpcRequestSpec::default()
                            };
                            let list = match sendComputeRpc(&client, &base, &req).await {
                                Ok(reply) if reply.ok => reply.tutorials,
                                _ => Vec::new(),
                            };
                            emit(&ctxC, &txC, NetEvent::RemoteTutorialsLoaded(list));
                        });
                    }
                    NetCmd::CaseSnapshot { caseDir, distro, bashrc } => {
                        let base = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::CaseSnapshot,
                                caseDir: caseDir.clone(),
                                distro: distro.unwrap_or_default(),
                                sshTarget,
                                bashrc: bashrc.unwrap_or_default(),
                                ..ComputeRpcRequestSpec::default()
                            };
                            let res = match sendComputeRpc(&client, &base, &req).await {
                                Ok(reply) if reply.ok => match reply.snapshot {
                                    Some(sn) => Ok((caseDir, sn)),
                                    None => Err("Empty CaseSnapshot in reply".into()),
                                },
                                Ok(reply) => Err(reply.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::CaseSnapshotLoaded(res));
                        });
                    }
                    NetCmd::CasePatch { caseDir, distro, bashrc, edits } => {
                        let base = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::CasePatch,
                                caseDir: caseDir.clone(),
                                distro: distro.unwrap_or_default(),
                                sshTarget,
                                bashrc: bashrc.unwrap_or_default(),
                                edits,
                                ..ComputeRpcRequestSpec::default()
                            };
                            let res = match sendComputeRpc(&client, &base, &req).await {
                                Ok(reply) if reply.ok => Ok((caseDir, reply.filesWritten)),
                                Ok(reply) => Err(reply.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::CasePatchDone(res));
                        });
                    }
                    NetCmd::CaseMesher { caseDir, spec } => {
                        let base = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::CaseMesher,
                                sshTarget,
                                caseDir: caseDir.clone(),
                                mesherSpec: Some(spec),
                                ..ComputeRpcRequestSpec::default()
                            };
                            let res = match sendComputeRpc(&client, &base, &req).await {
                                Ok(reply) if reply.ok => Ok((caseDir, reply.filesWritten)),
                                Ok(reply) => Err(reply.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::CaseMesherDone(res));
                        });
                    }
                    NetCmd::RemoteUploadArchive {
                        localDir,
                        caseName,
                        serverWorkspace,
                        filter,
                    } => {
                        let base = cfg.computeUrl.trim_end_matches('/').to_string();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let packed = tokio::task::spawn_blocking(move || packCaseArchive(&localDir, &filter)).await;
                            let bytes = match packed {
                                Ok(Ok(b)) => b,
                                Ok(Err(e)) => {
                                    emit(&ctxC, &txC, NetEvent::RemoteArchiveUploaded(Err(format!("Archive pack failed: {e}"))));
                                    return;
                                }
                                Err(e) => {
                                    emit(&ctxC, &txC, NetEvent::RemoteArchiveUploaded(Err(format!("Pack task failed: {e}"))));
                                    return;
                                }
                            };
                            let targetDir = format!("{}/{}", serverWorkspace.trim_end_matches('/'), caseName);
                            let url = format!(
                                "{base}/api/case/uploadArchive?caseDir={}&caseName={}",
                                encodeQueryParam(&targetDir),
                                encodeQueryParam(&caseName)
                            );
                            let res = match client.post(&url).body(bytes).send().await {
                                Ok(resp) => match resp.bytes().await {
                                    Ok(raw) => match decodeComputeRpcResponse(&raw) {
                                        Ok(reply) if reply.ok => {
                                            let cd = if reply.caseDir.is_empty() { targetDir } else { reply.caseDir };
                                            Ok((cd, reply.filesUnpacked as usize))
                                        }
                                        Ok(reply) => Err(reply.errorMsg),
                                        Err(e) => Err(e),
                                    },
                                    Err(e) => Err(format!("Read error: {e}")),
                                },
                                Err(e) => Err(format!("freeFOAMCompute unreachable: {e}")),
                            };
                            emit(&ctxC, &txC, NetEvent::RemoteArchiveUploaded(res));
                        });
                    }
                    NetCmd::RemoteExportArchive {
                        caseDir,
                        destFile,
                        filter,
                    } => {
                        let url = format!(
                            "{}/api/case/exportArchive?caseDir={}&includeSetup={}&includeMesh={}&includeProcessors={}&includeTimeDirs={}",
                            cfg.computeUrl.trim_end_matches('/'),
                            encodeQueryParam(&caseDir),
                            filter.includeSetupAndGeom,
                            filter.includeBaseMesh,
                            filter.includeProcessors,
                            filter.includeTimeDirsAndLogs
                        );
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let res = match client.get(&url).send().await {
                                Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                                    Ok(bytes) => match std::fs::write(&destFile, &bytes) {
                                        Ok(()) => Ok((destFile, bytes.len())),
                                        Err(e) => Err(format!("Write failed: {e}")),
                                    },
                                    Err(e) => Err(format!("Download error: {e}")),
                                },
                                Ok(resp) => match resp.bytes().await {
                                    Ok(raw) => match decodeComputeRpcResponse(&raw) {
                                        Ok(reply) if !reply.errorMsg.is_empty() => Err(reply.errorMsg),
                                        _ => Err("HTTP error".into()),
                                    },
                                    Err(_) => Err("HTTP error".into()),
                                },
                                Err(e) => Err(format!("freeFOAMCompute unreachable: {e}")),
                            };
                            emit(&ctxC, &txC, NetEvent::RemoteArchiveExported(res));
                        });
                    }
                    NetCmd::RemoteCaseTree { caseDir } => {
                        let cUrl = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::CaseTree,
                                sshTarget,
                                caseDir: caseDir.clone(),
                                ..Default::default()
                            };
                            let res = match sendComputeRpc(&client, &cUrl, &req).await {
                                Ok(r) if r.ok => Ok((caseDir, r.treeEntries)),
                                Ok(r) => Err(r.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::RemoteCaseTreeLoaded(res));
                        });
                    }
                    NetCmd::RemoteReadFile { caseDir, relPath } => {
                        let cUrl = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::CaseReadFile,
                                sshTarget,
                                caseDir: caseDir.clone(),
                                relPath: relPath.clone(),
                                ..Default::default()
                            };
                            let res = match sendComputeRpc(&client, &cUrl, &req).await {
                                Ok(r) if r.ok => Ok((caseDir, relPath, r.content)),
                                Ok(r) => Err(r.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::RemoteFileLoaded(res));
                        });
                    }
                    NetCmd::RemoteWriteFile { caseDir, relPath, content } => {
                        let cUrl = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::CaseWriteFile,
                                sshTarget,
                                caseDir: caseDir.clone(),
                                relPath: relPath.clone(),
                                content,
                                ..Default::default()
                            };
                            let res = match sendComputeRpc(&client, &cUrl, &req).await {
                                Ok(r) if r.ok => Ok((caseDir, relPath, r.bytesWritten)),
                                Ok(r) => Err(r.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::RemoteFileSaved(res));
                        });
                    }
                    NetCmd::WatchCaseResiduals { caseDir, solverId, anchorToEnd } => {
                        let cUrl = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::WatchCaseResiduals,
                                sshTarget,
                                caseDir,
                                command: solverId,
                                anchorToEnd,
                                ..Default::default()
                            };
                            let _ = sendComputeRpc(&client, &cUrl, &req).await;
                        });
                    }
                    NetCmd::ListWslDistros => {
                        let cUrl = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::WslDistros,
                                sshTarget,
                                ..Default::default()
                            };
                            if let Ok(reply) = sendComputeRpc(&client, &cUrl, &req).await
                                && reply.ok
                            {
                                emit(&ctxC, &txC, NetEvent::WslDistrosLoaded(reply.distros));
                            }
                        });
                    }
                    NetCmd::CaseValidate { caseDir } => {
                        let cUrl = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::CaseValidate,
                                sshTarget,
                                caseDir: caseDir.clone(),
                                ..Default::default()
                            };
                            let res = match sendComputeRpc(&client, &cUrl, &req).await {
                                Ok(r) if r.ok => Ok((caseDir, r.issues)),
                                Ok(r) => Err(r.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::CaseValidated(res));
                        });
                    }
                    NetCmd::CaseMonitors { caseDir } => {
                        let cUrl = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::CaseMonitors,
                                sshTarget,
                                caseDir: caseDir.clone(),
                                ..Default::default()
                            };
                            let res = match sendComputeRpc(&client, &cUrl, &req).await {
                                Ok(r) if r.ok => Ok((caseDir, r.monitors)),
                                Ok(r) => Err(r.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::CaseMonitorsLoaded(res));
                        });
                    }
                    NetCmd::CaseFileOp { caseDir, opKind, relPath, destRelPath } => {
                        let cUrl = cfg.computeUrl.clone();
                        let sshTarget = activeSshTarget.clone().unwrap_or_default();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = ComputeRpcRequestSpec {
                                kind: ComputeRpcKindSpec::CaseFileOp,
                                sshTarget,
                                caseDir: caseDir.clone(),
                                fileOpKind: opKind.clone(),
                                relPath: relPath.clone(),
                                destRelPath,
                                ..Default::default()
                            };
                            let res = match sendComputeRpc(&client, &cUrl, &req).await {
                                Ok(r) if r.ok => Ok((caseDir, opKind)),
                                Ok(r) => Err(r.errorMsg),
                                Err(e) => Err(e),
                            };
                            emit(&ctxC, &txC, NetEvent::CaseFileOpDone(res));
                        });
                    }
                    NetCmd::ClearCache { cacheDir } => {
                        let base = cfg.engineUrl.clone();
                        let tok = cfg.token.clone();
                        let client = http.clone();
                        let ctxC = ctx.clone();
                        let txC = evtTx.clone();
                        tokio::spawn(async move {
                            let req = EngineRpcRequestSpec {
                                kind: EngineRpcKindSpec::ClearCache,
                                path: cacheDir.clone(),
                                ..EngineRpcRequestSpec::default()
                            };
                            match sendEngineRpc(&client, &base, &tok, &req).await {
                                Ok(r) if r.ok => emit(&ctxC, &txC, NetEvent::Notice(format!("Cleared cache directory '{cacheDir}' via Engine."))),
                                Ok(r) => emit(&ctxC, &txC, NetEvent::CadError(format!("ClearCache failed: {}", r.errorMsg))),
                                Err(e) => emit(&ctxC, &txC, NetEvent::CadError(format!("ClearCache error: {e}"))),
                            }
                        });
                    }
                }
            }
        }
    }
}

fn spawnPtyWs(
    computeUrl: &str,
    distro: &str,
    sshTarget: Option<&str>,
    ctx: egui::Context,
    evtTx: Sender<NetEvent>,
) -> (asyncMpsc::UnboundedSender<Vec<u8>>, tokio::task::JoinHandle<()>) {
    let (inTx, mut inRx) = asyncMpsc::unbounded_channel::<Vec<u8>>();
    let mut path = "/ws/pty".to_string();
    let mut sep = '?';
    if !distro.trim().is_empty() {
        path.push(sep);
        path.push_str("distro=");
        path.push_str(&encodeQueryParam(distro.trim()));
        sep = '&';
    }
    if let Some(ssh) = sshTarget.map(str::trim).filter(|s| !s.is_empty()) {
        path.push(sep);
        path.push_str("sshTarget=");
        path.push_str(&encodeQueryParam(ssh));
    }
    let wsUrl = httpToWs(computeUrl, &path);

    let handle = tokio::spawn(async move {
        let Ok((wsStream, _)) = tokio_tungstenite::connect_async(&wsUrl).await else {
            return;
        };
        let (mut write, mut read) = wsStream.split();

        let sendTask = tokio::spawn(async move {
            while let Some(msg) = inRx.recv().await {
                if write.send(WsMsg::Binary(msg.into())).await.is_err() {
                    break;
                }
            }
        });

        while let Some(Ok(msg)) = read.next().await {
            match msg {
                WsMsg::Binary(bytes) => {
                    if let Ok(parsed) = decodePtyServerFrame(&bytes) {
                        match parsed {
                            PtyServerFrame::Data(raw) => {
                                if !raw.is_empty() {
                                    emitCoalesced(&ctx, &evtTx, NetEvent::PtyBytes(raw));
                                }
                            }
                            PtyServerFrame::Ready { distro } => {
                                emit(&ctx, &evtTx, NetEvent::PtyReady(distro));
                            }
                            PtyServerFrame::Exit { message } => {
                                emit(&ctx, &evtTx, NetEvent::PtyExit(message));
                                break;
                            }
                        }
                    }
                }
                WsMsg::Close(_) => break,
                _ => {}
            }
        }
        sendTask.abort();
    });

    (inTx, handle)
}

fn spawnTelemetryWs(
    computeUrl: &str,
    ctx: egui::Context,
    evtTx: Sender<NetEvent>,
) -> tokio::task::JoinHandle<()> {
    let wsUrl = httpToWs(computeUrl, "/ws/telemetry");
    tokio::spawn(async move {
        let Ok((wsStream, _)) = tokio_tungstenite::connect_async(&wsUrl).await else {
            return;
        };
        let (_write, mut read) = wsStream.split();
        while let Some(Ok(msg)) = read.next().await {
            if let WsMsg::Binary(bytes) = msg
                && let Ok(parsed) = decodeTelemetryFrame(&bytes)
            {
                match parsed {
                    TelemetryFrame::Started { command, pid } => {
                        emit(&ctx, &evtTx, NetEvent::JobState(true));
                        emit(&ctx, &evtTx, NetEvent::JobLog(format!("[job pid={pid}] {command}")));
                    }
                    TelemetryFrame::Log { line } => emitCoalesced(&ctx, &evtTx, NetEvent::JobLog(line)),
                    TelemetryFrame::Sample(sample) => emitCoalesced(&ctx, &evtTx, NetEvent::Telemetry(sample)),
                    TelemetryFrame::CheckMesh {
                        ok,
                        failedChecks,
                        maxNonOrtho,
                        maxSkewness,
                        maxAspectRatio,
                    } => emit(&ctx, &evtTx, NetEvent::CheckMeshReported {
                        ok,
                        failedChecks,
                        maxNonOrtho,
                        maxSkewness,
                        maxAspectRatio,
                    }),
                    TelemetryFrame::Finished { exitCode, cancelled } => {
                        emit(&ctx, &evtTx, NetEvent::JobState(false));
                        let tag = if cancelled { "cancelled" } else { "finished" };
                        emit(&ctx, &evtTx, NetEvent::Notice(format!("Job {tag} (exit={exitCode}).")));
                    }
                }
            }
        }
    })
}

fn encodeQueryParam(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

async fn sendCadRpc(
    client: &reqwest::Client,
    base: &str,
    tok: &str,
    reqBytes: Vec<u8>,
) -> Result<CadRpcReply, String> {
    let url = format!("{}/api/cad/rpc", base.trim_end_matches('/'));
    let resp = authPost(client, &url, tok)
        .header("Content-Type", "application/octet-stream")
        .body(reqBytes)
        .send()
        .await
        .map_err(|e| format!("freeFOAMEngine unreachable ({url}): {e}"))?;
    let status = resp.status();
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("CAD RPC read error: {e}"))?;
    if !bytes.is_empty()
        && let Ok(reply) = decodeCadRpcResponse(&bytes)
    {
        return Ok(reply);
    }
    Err(format!(
        "CAD RPC decode error (HTTP {}): {}",
        status.as_u16(),
        String::from_utf8_lossy(&bytes)
    ))
}

struct CadImportQueued {
    client: reqwest::Client,
    paths: Vec<String>,
    displayName: String,
    cacheDir: String,
    unitMode: String,
    scale: f64,
    tessAngleDeg: f64,
    featureAngleDeg: f64,
    keepStlSolids: bool,
    originMode: String,
    importMode: String,
    clearCache: bool,
}

enum CadQueueItem {
    Import {
        reqGen: u64,
        base: String,
        tok: String,
        remote: bool,
        req: CadImportQueued,
        ctx: egui::Context,
        tx: Sender<NetEvent>,
    },
    Op {
        client: reqwest::Client,
        base: String,
        tok: String,
        opCode: CadOpCodeSpec,
        payload: Vec<u8>,
        ctx: egui::Context,
        tx: Sender<NetEvent>,
    },
    LiveOp {
        reqGen: u64,
        client: reqwest::Client,
        base: String,
        tok: String,
        opCode: CadOpCodeSpec,
        phase: LivePhaseSpec,
        payload: Vec<u8>,
        ctx: egui::Context,
        tx: Sender<NetEvent>,
    },
    LoadCache {
        client: reqwest::Client,
        base: String,
        tok: String,
        chainHash: String,
        restoreName: Option<String>,
        payload: Vec<u8>,
        ctx: egui::Context,
        tx: Sender<NetEvent>,
    },
}

async fn handleCadOpRpc(
    client: &reqwest::Client,
    base: &str,
    tok: &str,
    opCode: CadOpCodeSpec,
    reqBytes: Vec<u8>,
    ctx: &egui::Context,
    tx: &Sender<NetEvent>,
) {
    match sendCadRpc(client, base, tok, reqBytes).await {
        Ok(reply) if reply.ok => {
            let chainHash = (!reply.chainHash.is_empty()).then_some(reply.chainHash);
            if reply.cadmBytes.is_empty() {
                emit(ctx, tx, NetEvent::CadCacheSynced {
                    chainHash: chainHash.unwrap_or_default(),
                    cadMeta: Some(reply.meta),
                });
            } else {
                match CadmChunk::decode(&reply.cadmBytes) {
                    Ok(chunk) => emit(ctx, tx, NetEvent::CadmLoaded {
                        name: format!("{}.cadm", opCode.asStr()),
                        chunk,
                        sourceHash: None,
                        chainHash,
                        patchNames: reply.patchNames,
                        stlInfo: None,
                        cadMeta: Some(reply.meta),
                        append: false,
                    }),
                    Err(e) => emit(ctx, tx, NetEvent::CadError(format!("CADM decode error: {e}"))),
                }
            }
        }
        Ok(reply) => emit(ctx, tx, NetEvent::CadError(format!(
            "freeFOAMEngine '{}' failed: {}",
            opCode.asStr(),
            reply.errorMsg
        ))),
        Err(e) => emit(ctx, tx, NetEvent::CadError(e)),
    }
}
