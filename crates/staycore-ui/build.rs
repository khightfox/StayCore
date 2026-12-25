//! Embeds `assets/icon.ico` into the Windows executable resource table (`IDI_APPLICATION` = 32512)
//! so Explorer, shortcuts, Taskbar, and Alt+Tab all display the official STAYCORE icon.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/Icon.ico");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest_dir = std::path::PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR missing"),
    );
    let root_ico = manifest_dir
        .join("..")
        .join("..")
        .join("assets")
        .join("Icon.ico");
    let ico_path = if root_ico.is_file() {
        root_ico
    } else {
        manifest_dir.join("assets").join("icon.ico")
    };
    if !ico_path.is_file() {
        return;
    }
    let Some(rc_exe) = find_windows_rc_exe() else {
        println!("cargo:warning=Windows SDK rc.exe not found; executable icon was not embedded.");
        return;
    };
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR missing"));
    let rc_file = out_dir.join("staycore_icon.rc");
    let res_file = out_dir.join("staycore_icon.res");
    let ico_escaped = ico_path.to_string_lossy().replace('\\', "\\\\");
    let rc_content = format!("32512 ICON \"{ico_escaped}\"\n");
    std::fs::write(&rc_file, rc_content).expect("failed to write rc file");

    let status = std::process::Command::new(rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_file)
        .arg(&rc_file)
        .status()
        .expect("failed to execute rc.exe");
    if !status.success() {
        panic!("rc.exe failed with status {status}");
    }
    println!("cargo:rustc-link-arg-bins={}", res_file.display());
}

fn find_windows_rc_exe() -> Option<std::path::PathBuf> {
    let kits_bin = std::path::PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = std::fs::read_dir(kits_bin).ok()?;
    let mut versions: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|e| e.path().join("x64").join("rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    versions.sort();
    versions.pop()
}
