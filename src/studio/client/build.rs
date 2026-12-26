#![allow(non_snake_case)]

fn main() {
    println!("cargo:rerun-if-changed=freeFOAMStudio.manifest");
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
        }
    }
}
