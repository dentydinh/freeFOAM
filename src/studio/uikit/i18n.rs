use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const DEFAULT_LOCALE: &str = "en_US";

const EMBED_SYS_EN_US: &str = include_str!("../../../assets/i18n/system/en_US.toml");
const EMBED_GUIDE_SNAPPY_EN_US: &str =
    include_str!("../../../assets/i18n/guide/en_US/snappyHexMesh.toml");
const EMBED_GUIDE_CFMESH_EN_US: &str =
    include_str!("../../../assets/i18n/guide/en_US/cfMesh.toml");
const EMBED_GUIDE_NEWCASE_EN_US: &str =
    include_str!("../../../assets/i18n/guide/en_US/newCase.toml");
const EMBED_GUIDE_PHYSICS_EN_US: &str =
    include_str!("../../../assets/i18n/guide/en_US/physics.toml");
const EMBED_GUIDE_SOLVE_EN_US: &str =
    include_str!("../../../assets/i18n/guide/en_US/solve.toml");
const EMBED_GUIDE_SETTINGS_EN_US: &str =
    include_str!("../../../assets/i18n/guide/en_US/settings.toml");
const EMBED_GUIDE_VIEWPORT_EN_US: &str =
    include_str!("../../../assets/i18n/guide/en_US/viewport.toml");
const EMBED_GUIDE_CAD_EN_US: &str =
    include_str!("../../../assets/i18n/guide/en_US/cad.toml");

#[derive(Debug, Clone, Deserialize)]
pub struct GuideEntry {
    pub title: String,
    #[serde(default)]
    pub dictKey: String,
    pub summary: String,
    #[serde(default)]
    pub hint: String,
}

struct I18nStore {
    localeNames: BTreeMap<String, String>,
    systemTables: BTreeMap<String, BTreeMap<String, String>>,
    guideTables: BTreeMap<String, BTreeMap<String, GuideEntry>>,
}

static STORE: OnceLock<I18nStore> = OnceLock::new();

fn flattenTomlStrings(prefix: &str, val: &toml::Value, out: &mut BTreeMap<String, String>) {
    match val {
        toml::Value::String(s) => {
            if !prefix.is_empty() {
                out.insert(prefix.to_string(), s.clone());
            }
        }
        toml::Value::Table(tbl) => {
            for (k, v) in tbl {
                let next = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flattenTomlStrings(&next, v, out);
            }
        }
        _ => {}
    }
}

fn parseSystemToml(src: &str) -> (Option<String>, BTreeMap<String, String>) {
    let mut flat = BTreeMap::new();
    let Ok(val) = toml::from_str::<toml::Value>(src) else {
        return (None, flat);
    };
    flattenTomlStrings("", &val, &mut flat);
    let name = flat.get("localeName").cloned();
    (name, flat)
}

fn parseGuideToml(src: &str, out: &mut BTreeMap<String, GuideEntry>) {
    if let Ok(map) = toml::from_str::<BTreeMap<String, GuideEntry>>(src) {
        for (k, v) in map {
            out.insert(k, v);
        }
    }
}

fn candidateI18nRoots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.join("assets").join("i18n"));
            if let Some(p1) = dir.parent() {
                roots.push(p1.join("assets").join("i18n"));
                if let Some(p2) = p1.parent() {
                    roots.push(p2.join("assets").join("i18n"));
                }
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd.join("assets").join("i18n"));
    }
    roots
}

fn overlayDiskRoot(root: &Path, store: &mut I18nStore) {
    let sysDir = root.join("system");
    if let Ok(entries) = std::fs::read_dir(&sysDir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            let Some(locale) = p.file_stem().and_then(|s| s.to_str()).map(str::to_string) else {
                continue;
            };
            if let Ok(raw) = std::fs::read_to_string(&p) {
                let (name, map) = parseSystemToml(&raw);
                if let Some(n) = name {
                    store.localeNames.insert(locale.clone(), n);
                } else {
                    store.localeNames.entry(locale.clone()).or_insert_with(|| locale.clone());
                }
                let tbl = store.systemTables.entry(locale).or_default();
                for (k, v) in map {
                    tbl.insert(k, v);
                }
            }
        }
    }

    let guideRoot = root.join("guide");
    if let Ok(locDirs) = std::fs::read_dir(&guideRoot) {
        for locDir in locDirs.flatten() {
            let lp = locDir.path();
            if !lp.is_dir() {
                continue;
            }
            let Some(locale) = lp.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
                continue;
            };
            let tbl = store.guideTables.entry(locale).or_default();
            if let Ok(files) = std::fs::read_dir(&lp) {
                for f in files.flatten() {
                    let fp = f.path();
                    if fp.extension().and_then(|e| e.to_str()) == Some("toml")
                        && let Ok(raw) = std::fs::read_to_string(&fp)
                    {
                        parseGuideToml(&raw, tbl);
                    }
                }
            }
        }
    }
}

fn store() -> &'static I18nStore {
    STORE.get_or_init(|| {
        let mut s = I18nStore {
            localeNames: BTreeMap::new(),
            systemTables: BTreeMap::new(),
            guideTables: BTreeMap::new(),
        };

        let (enName, enSys) = parseSystemToml(EMBED_SYS_EN_US);
        s.localeNames.insert(
            DEFAULT_LOCALE.to_string(),
            enName.unwrap_or_else(|| "English (US)".to_string()),
        );
        s.systemTables.insert(DEFAULT_LOCALE.to_string(), enSys);

        let mut enGuides = BTreeMap::new();
        for raw in [
            EMBED_GUIDE_SNAPPY_EN_US,
            EMBED_GUIDE_CFMESH_EN_US,
            EMBED_GUIDE_NEWCASE_EN_US,
            EMBED_GUIDE_PHYSICS_EN_US,
            EMBED_GUIDE_SOLVE_EN_US,
            EMBED_GUIDE_SETTINGS_EN_US,
            EMBED_GUIDE_VIEWPORT_EN_US,
            EMBED_GUIDE_CAD_EN_US,
        ] {
            parseGuideToml(raw, &mut enGuides);
        }
        s.guideTables.insert(DEFAULT_LOCALE.to_string(), enGuides);

        for root in candidateI18nRoots() {
            if root.is_dir() {
                overlayDiskRoot(&root, &mut s);
            }
        }
        s
    })
}

pub fn setActiveLocale(ctx: &egui::Context, locale: &str) {
    let key = egui::Id::NULL.with("ffActiveLocale");
    let eff = if locale.trim().is_empty() {
        DEFAULT_LOCALE.to_string()
    } else {
        locale.trim().to_string()
    };
    ctx.data_mut(|d| d.insert_temp(key, eff));
}

pub fn activeLocale(ctx: &egui::Context) -> String {
    let key = egui::Id::NULL.with("ffActiveLocale");
    ctx.data(|d| {
        d.get_temp::<String>(key)
            .unwrap_or_else(|| DEFAULT_LOCALE.to_string())
    })
}

pub fn availableLocales() -> Vec<(String, String)> {
    store()
        .localeNames
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

pub fn guide(locale: &str, key: &str) -> Option<&'static GuideEntry> {
    if key.is_empty() {
        return None;
    }
    let st = store();
    st.guideTables
        .get(locale)
        .and_then(|m| m.get(key))
        .or_else(|| st.guideTables.get(DEFAULT_LOCALE).and_then(|m| m.get(key)))
}
