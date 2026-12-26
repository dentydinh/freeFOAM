use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Cursor;
use std::path::{Component, Path, PathBuf};

pub const FFCA_MAGIC: [u8; 4] = *b"FFCA";
pub const FFCA_VERSION: u32 = 1;
pub const BASE_MESH_WARN_BYTES: u64 = 500 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseSyncFilter {
    #[serde(default = "defaultTrue")]
    pub includeSetupAndGeom: bool,
    #[serde(default = "defaultTrue")]
    pub includeBaseMesh: bool,
    #[serde(default)]
    pub includeProcessors: bool,
    #[serde(default)]
    pub includeTimeDirsAndLogs: bool,
}

fn defaultTrue() -> bool {
    true
}

impl Default for CaseSyncFilter {
    fn default() -> Self {
        Self {
            includeSetupAndGeom: true,
            includeBaseMesh: true,
            includeProcessors: false,
            includeTimeDirsAndLogs: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseScanSummary {
    pub setupBytes: u64,
    pub setupFiles: usize,
    pub baseMeshBytes: u64,
    pub baseMeshFiles: usize,
    pub processorBytes: u64,
    pub processorDirs: usize,
    pub processorFiles: usize,
    pub timeAndLogBytes: u64,
    pub timeDirs: usize,
    pub timeAndLogFiles: usize,
}

impl CaseScanSummary {
    pub fn totalBytes(&self) -> u64 {
        self.setupBytes
            .saturating_add(self.baseMeshBytes)
            .saturating_add(self.processorBytes)
            .saturating_add(self.timeAndLogBytes)
    }

    pub fn selectedBytes(&self, filter: &CaseSyncFilter) -> u64 {
        let mut total = 0u64;
        if filter.includeSetupAndGeom {
            total = total.saturating_add(self.setupBytes);
        }
        if filter.includeBaseMesh {
            total = total.saturating_add(self.baseMeshBytes);
        }
        if filter.includeProcessors {
            total = total.saturating_add(self.processorBytes);
        }
        if filter.includeTimeDirsAndLogs {
            total = total.saturating_add(self.timeAndLogBytes);
        }
        total
    }

    pub fn recommendedFilter(&self) -> CaseSyncFilter {
        CaseSyncFilter {
            includeSetupAndGeom: true,
            includeBaseMesh: self.baseMeshBytes < BASE_MESH_WARN_BYTES,
            includeProcessors: false,
            includeTimeDirsAndLogs: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseItemCategory {
    SetupAndGeom,
    BaseMesh,
    Processors,
    TimeAndLogs,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteCaseEntry {
    pub relPath: String,
    pub isDir: bool,
    pub bytes: u64,
}

pub fn isSolvedTimeDirName(name: &str) -> bool {
    if name == "0" || name == "0.orig" || name.is_empty() {
        return false;
    }
    name.parse::<f64>().is_ok_and(|v| v.is_finite() && v > 0.0)
}

pub fn classifyTopLevelEntry(name: &str, isDir: bool) -> CaseItemCategory {
    if isDir && name.starts_with("processor") {
        return CaseItemCategory::Processors;
    }
    if isDir && (isSolvedTimeDirName(name) || name == "postProcessing" || name == "dynamicCode") {
        return CaseItemCategory::TimeAndLogs;
    }
    if !isDir && (name.starts_with("log.") || name.ends_with(".log")) {
        return CaseItemCategory::TimeAndLogs;
    }
    CaseItemCategory::SetupAndGeom
}

fn classifyRelPath(relPath: &str) -> CaseItemCategory {
    let norm = relPath.replace('\\', "/");
    let parts: Vec<&str> = norm.split('/').filter(|s| !s.is_empty()).collect();
    let Some(&first) = parts.first() else {
        return CaseItemCategory::SetupAndGeom;
    };
    if first.starts_with("processor") {
        return CaseItemCategory::Processors;
    }
    if first == "constant" && parts.get(1).is_some_and(|&s| s == "polyMesh") {
        return CaseItemCategory::BaseMesh;
    }
    if isSolvedTimeDirName(first)
        || first == "postProcessing"
        || first == "dynamicCode"
        || first.starts_with("log.")
        || first.ends_with(".log")
    {
        return CaseItemCategory::TimeAndLogs;
    }
    CaseItemCategory::SetupAndGeom
}

fn accumulateDir(dir: &Path, bytes: &mut u64, files: &mut usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            accumulateDir(&entry.path(), bytes, files);
        } else if ft.is_file() {
            *files += 1;
            if let Ok(m) = entry.metadata() {
                *bytes = bytes.saturating_add(m.len());
            }
        }
    }
}

pub fn scanCaseDir(caseDir: &Path) -> CaseScanSummary {
    let mut summary = CaseScanSummary::default();
    let Ok(entries) = fs::read_dir(caseDir) else {
        return summary;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".git" {
            continue;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if ft.is_dir() {
            if name == "constant" {
                if let Ok(constEntries) = fs::read_dir(&path) {
                    for ce in constEntries.flatten() {
                        let cname = ce.file_name().to_string_lossy().to_string();
                        let Ok(cft) = ce.file_type() else {
                            continue;
                        };
                        if cft.is_dir() && cname == "polyMesh" {
                            accumulateDir(
                                &ce.path(),
                                &mut summary.baseMeshBytes,
                                &mut summary.baseMeshFiles,
                            );
                        } else if cft.is_dir() {
                            accumulateDir(
                                &ce.path(),
                                &mut summary.setupBytes,
                                &mut summary.setupFiles,
                            );
                        } else if cft.is_file() {
                            summary.setupFiles += 1;
                            if let Ok(m) = ce.metadata() {
                                summary.setupBytes = summary.setupBytes.saturating_add(m.len());
                            }
                        }
                    }
                }
            } else {
                match classifyTopLevelEntry(&name, true) {
                    CaseItemCategory::Processors => {
                        summary.processorDirs += 1;
                        accumulateDir(
                            &path,
                            &mut summary.processorBytes,
                            &mut summary.processorFiles,
                        );
                    }
                    CaseItemCategory::TimeAndLogs => {
                        summary.timeDirs += 1;
                        accumulateDir(
                            &path,
                            &mut summary.timeAndLogBytes,
                            &mut summary.timeAndLogFiles,
                        );
                    }
                    CaseItemCategory::BaseMesh => {
                        accumulateDir(
                            &path,
                            &mut summary.baseMeshBytes,
                            &mut summary.baseMeshFiles,
                        );
                    }
                    CaseItemCategory::SetupAndGeom => {
                        accumulateDir(
                            &path,
                            &mut summary.setupBytes,
                            &mut summary.setupFiles,
                        );
                    }
                }
            }
        } else if ft.is_file() {
            let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
            match classifyTopLevelEntry(&name, false) {
                CaseItemCategory::TimeAndLogs => {
                    summary.timeAndLogFiles += 1;
                    summary.timeAndLogBytes = summary.timeAndLogBytes.saturating_add(sz);
                }
                _ => {
                    summary.setupFiles += 1;
                    summary.setupBytes = summary.setupBytes.saturating_add(sz);
                }
            }
        }
    }
    summary
}

pub fn shouldIncludeCategory(cat: CaseItemCategory, filter: &CaseSyncFilter) -> bool {
    match cat {
        CaseItemCategory::SetupAndGeom => filter.includeSetupAndGeom,
        CaseItemCategory::BaseMesh => filter.includeBaseMesh,
        CaseItemCategory::Processors => filter.includeProcessors,
        CaseItemCategory::TimeAndLogs => filter.includeTimeDirsAndLogs,
    }
}

fn collectFilteredFiles(
    root: &Path,
    cur: &Path,
    filter: &CaseSyncFilter,
    out: &mut Vec<(String, PathBuf)>,
) -> anyhow::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(cur)?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".git" {
            continue;
        }
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let cat = classifyRelPath(&rel);
        let ft = entry.file_type()?;
        if ft.is_dir() {
            if rel != "constant" && !shouldIncludeCategory(cat, filter) {
                continue;
            }
            collectFilteredFiles(root, &path, filter, out)?;
        } else if ft.is_file() && shouldIncludeCategory(cat, filter) {
            out.push((rel, path));
        }
    }
    Ok(())
}

pub fn packCaseArchive(caseDir: &Path, filter: &CaseSyncFilter) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(caseDir.is_dir(), "case directory does not exist: {}", caseDir.display());
    let mut files = Vec::new();
    collectFilteredFiles(caseDir, caseDir, filter, &mut files)?;

    let mut raw = Vec::new();
    raw.extend_from_slice(&FFCA_MAGIC);
    raw.extend_from_slice(&FFCA_VERSION.to_le_bytes());
    raw.extend_from_slice(&(files.len() as u32).to_le_bytes());

    for (rel, full) in files {
        let data = fs::read(&full)?;
        let relBytes = rel.as_bytes();
        raw.extend_from_slice(&(relBytes.len() as u32).to_le_bytes());
        raw.extend_from_slice(relBytes);
        raw.extend_from_slice(&(data.len() as u64).to_le_bytes());
        raw.extend_from_slice(&data);
    }

    let compressed = zstd::stream::encode_all(Cursor::new(raw), 3)?;
    Ok(compressed)
}

pub fn resolveSafeCaseFile(caseDir: &Path, relPath: &str) -> anyhow::Result<PathBuf> {
    let norm = relPath.trim().replace('\\', "/");
    anyhow::ensure!(!norm.is_empty(), "empty relative path");
    let rel = Path::new(&norm);
    anyhow::ensure!(!rel.is_absolute(), "absolute paths are forbidden");
    let mut clean = PathBuf::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(p) => clean.push(p),
            Component::CurDir => {}
            _ => anyhow::bail!("path traversal forbidden: {relPath}"),
        }
    }
    anyhow::ensure!(!clean.as_os_str().is_empty(), "invalid relative path");
    Ok(caseDir.join(clean))
}

pub fn formatBytesHuman(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

