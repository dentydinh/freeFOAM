#![allow(non_snake_case)]

#[cfg(target_os = "windows")]
fn findRcExe() -> Option<std::path::PathBuf> {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let cand = dir.join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let pf86 = std::env::var_os("ProgramFiles(x86)")?;
    let binRoot = std::path::PathBuf::from(pf86).join("Windows Kits").join("10").join("bin");
    let entries = std::fs::read_dir(&binRoot).ok()?;
    let mut versions: Vec<(Vec<u64>, std::path::PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let parts: Vec<u64> = name.split('.').filter_map(|p| p.parse::<u64>().ok()).collect();
        if parts.is_empty() {
            continue;
        }
        let cand = entry.path().join("x64").join("rc.exe");
        if cand.is_file() {
            versions.push((parts, cand));
        }
    }
    versions.sort_by(|a, b| a.0.cmp(&b.0));
    versions.pop().map(|(_, p)| p)
}

fn main() {
    println!("cargo:rerun-if-changed=freeFOAMStudio.manifest");
    println!("cargo:rerun-if-changed=freeFOAMStudio.rc");
    println!("cargo:rerun-if-changed=../../../assets/brand/freeFOAMStudio.ico");
    #[cfg(target_os = "windows")]
    {
        let targetEnv = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
        if targetEnv == "msvc" {
            let manifestDir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
            let manifestPath = std::path::Path::new(&manifestDir).join("freeFOAMStudio.manifest");
            println!("cargo:rustc-link-arg-bin=freeFOAMStudio=/MANIFEST:EMBED");
            println!(
                "cargo:rustc-link-arg-bin=freeFOAMStudio=/MANIFESTINPUT:{}",
                manifestPath.display()
            );
            let outDir = std::env::var("OUT_DIR").unwrap_or_default();
            let rcPath = std::path::Path::new(&manifestDir).join("freeFOAMStudio.rc");
            let resPath = std::path::Path::new(&outDir).join("freeFOAMStudio.res");
            if let Some(rcExe) = findRcExe() {
                let status = std::process::Command::new(&rcExe)
                    .arg("/nologo")
                    .arg("/fo")
                    .arg(&resPath)
                    .arg(&rcPath)
                    .status()
                    .unwrap_or_else(|e| panic!("failed to run rc.exe ({}): {e}", rcExe.display()));
                assert!(status.success(), "rc.exe failed with status {status}");
                println!("cargo:rustc-link-arg-bin=freeFOAMStudio={}", resPath.display());
            } else {
                panic!("rc.exe not found in PATH or Windows Kits/10/bin");
            }
        }
    }
}
