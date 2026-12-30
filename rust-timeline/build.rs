use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/super-timeline.ico");
    println!("cargo:rerun-if-changed=assets/icon/icon.rc");
    if env::var_os("CARGO_FEATURE_DESKTOP").is_none()
        || env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }

    let resource = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icon.res");
    let status = Command::new("rc.exe")
        .current_dir("assets/icon")
        .args(["/nologo", "/fo"])
        .arg(&resource)
        .arg("icon.rc")
        .status()
        .expect("请使用 build.ps1 加载 Windows SDK");
    assert!(status.success(), "无法编译应用图标资源");
    println!(
        "cargo:rustc-link-arg-bin=super-timeline={}",
        resource.display()
    );
}
