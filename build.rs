use std::{path::PathBuf, process::Command};

fn find_rc_exe() -> Option<PathBuf> {
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(&kits) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.join("x64").join("rc.exe").exists())
            .collect();
        versions.sort();
        if let Some(latest) = versions.pop() {
            return Some(latest.join("x64").join("rc.exe"));
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/fluxpad.rc");
    println!("cargo:rerun-if-changed=assets/fluxpad.ico");
    println!("cargo:rerun-if-changed=assets/fluxpad.manifest");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let rc_file = PathBuf::from("assets/fluxpad.rc");
    if !rc_file.exists() || !PathBuf::from("assets/fluxpad.ico").exists() {
        return;
    }
    if let Some(rc) = find_rc_exe() {
        let res_out = out_dir.join("fluxpad.res");
        let status = Command::new(rc)
            .args(["/nologo", "/fo"])
            .arg(&res_out)
            .arg(&rc_file)
            .status();
        if let Ok(s) = status {
            if s.success() {
                println!("cargo:rustc-link-arg-bin=fluxpad={}", res_out.display());
            }
        }
    }
}
