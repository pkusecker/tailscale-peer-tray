use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=src/app.manifest");

    if !cfg!(windows) {
        return;
    }

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico = forward_slashes(&manifest_dir.join("assets/app.ico"));
    let manifest = forward_slashes(&manifest_dir.join("src/app.manifest"));
    let rc_path = out_dir.join("app.rc");
    let obj_path = out_dir.join("app_res.o");

    std::fs::write(&rc_path, format!("1 ICON \"{}\"\n1 24 \"{}\"\n", ico, manifest))
        .expect("write app.rc");

    let windres = std::env::var_os("WINDRES").unwrap_or_else(|| "windres".into());
    let mut cmd = Command::new(&windres);
    cmd.arg("--use-temp-file")
        .arg("-O")
        .arg("coff")
        .arg("-F")
        .arg("pe-x86-64")
        .arg("-o")
        .arg(&obj_path)
        .arg(&rc_path);

    let local_cpp = manifest_dir.join(".tools/mingw/noop-cpp.exe");
    if local_cpp.is_file() {
        cmd.arg(format!(
            "--preprocessor={}",
            local_cpp.to_string_lossy().replace('\\', "/")
        ));
        cmd.env("PATH", prepend_path(&manifest_dir.join(".tools/mingw")));
    }

    match cmd.output() {
        Ok(out) if out.status.success() => {
            println!("cargo:rustc-link-arg={}", obj_path.display());
        }
        Ok(out) => {
            println!(
                "cargo:warning=windres failed (resources skipped): {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        Err(e) => {
            println!("cargo:warning=windres not found (resources skipped): {}", e);
        }
    }
}

fn forward_slashes(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn prepend_path(dir: &Path) -> std::ffi::OsString {
    let mut paths = vec![dir.to_path_buf()];
    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    std::env::join_paths(paths).unwrap_or_default()
}
