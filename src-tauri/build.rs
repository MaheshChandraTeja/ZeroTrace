//! Build script.

use std::{env, fs, path::{Path, PathBuf}};

fn main() {
    println!("cargo:rerun-if-changed=../resources/compliance/mappings.json");
    println!("cargo:rerun-if-changed=../resources/compliance/profiles.json");
    println!("cargo:rerun-if-changed=../resources/report-templates/report.hbs");
    println!("cargo:rerun-if-changed=../resources/report-templates/certificate.hbs");
    println!("cargo:rerun-if-changed=../resources/report-templates/partials/header.hbs");
    println!("cargo:rerun-if-changed=../resources/icons");
    println!("cargo:rerun-if-changed=../resources/tools");
    println!("cargo:rerun-if-changed=../resources/windows");
    mirror_repo_resources_into_src_tauri();
    mirror_icons_from_resources();
    stamp_build_metadata();
    tauri_build::build();
}

fn stamp_build_metadata() {
    let now = chrono::Utc::now().to_rfc3339();
    println!("cargo:rustc-env=BUILD_TIME={}", now);
    let git_hash = std::process::Command::new("git")
        .args(["rev-parse", "--short=12", "HEAD"])
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
            } else {
                None
            }
        })
        .unwrap_or_else(|| "nogit".into());
    println!("cargo:rustc-env=GIT_HASH={}", git_hash);
}

fn mirror_icons_from_resources() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = manifest_dir.join("../resources/icons");
    let dst = manifest_dir.join("icons");

    if !src.exists() {
        return;
    }
    let _ = fs::create_dir_all(&dst);
    if let Ok(entries) = fs::read_dir(&src) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Some(ext) = p.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()) {
                if ext == "png" || ext == "ico" {
                    let target = dst.join(p.file_name().unwrap());
                    println!("cargo:rerun-if-changed={}", p.display());
                    let _ = fs::copy(&p, &target);
                }
            }
        }
    }
    let dev_icon = dst.join("icon.png");
    if !dev_icon.exists() {
        let candidate = pick_first_png(&dst).or_else(|| pick_first_png(&src));
        if let Some(c) = candidate {
            let _ = fs::copy(&c, &dev_icon);
        }
    }
}
fn mirror_repo_resources_into_src_tauri() {
    use std::io;

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = manifest_dir.join("../resources");
    let dst = manifest_dir.join("resources");

    if !src.exists() {
        return;
    }
    let _ = fs::create_dir_all(&dst);
    fn copy_dir_all(src: &Path, dst: &Path) -> io::Result<()> {
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let ty = entry.file_type()?;
            let from = entry.path();
            let to = dst.join(entry.file_name());
            if ty.is_dir() {
                let _ = fs::create_dir_all(&to);
                copy_dir_all(&from, &to)?;
            } else if ty.is_file() {
                println!("cargo:rerun-if-changed={}", from.display());
                let _ = fs::copy(&from, &to);
            }
        }
        Ok(())
    }

    let _ = copy_dir_all(&src, &dst);
}

fn pick_first_png(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.eq_ignore_ascii_case("png"))
            .unwrap_or(false)
    })
}



