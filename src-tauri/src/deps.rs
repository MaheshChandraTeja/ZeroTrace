//! Optional dependency downloader/resolver.
//!
//! Best-effort helpers to fetch external tools (e.g., smartctl, wkhtmltopdf)
//! at runtime using the system's downloader (PowerShell Invoke-WebRequest on
//! Windows; curl on Unix). All operations are optional and non-fatal.
//!
//! Control via env vars:
//! - `ZT_AUTO_FETCH_DEPS=1` enables opportunistic fetch when a dep is missing.
//! - `ZT_DEPS_DIR` overrides the destination directory for fetched tools.
//! - `ZT_SMARTCTL_URL` optional URL to fetch a smartctl binary.
//! - `ZT_WKHTMLTOPDF_URL` optional URL to fetch a wkhtmltopdf binary.
//! - `ZT_WEASYPRINT_URL` optional URL to fetch a weasyprint binary.
//!
//! Note: We do not extract archives; provide direct binary URLs when using
//! these helpers. If not provided or fetch fails, the app continues.

#![forbid(unsafe_code)]

use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use tracing::{info, warn};

/// Resolve a writable tools directory for downloaded binaries.
pub fn tools_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("ZT_DEPS_DIR") { return PathBuf::from(custom); }
    // Prefer next to the running executable to keep everything self-contained.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("resources").join("tools");
            let _ = fs::create_dir_all(&p);
            return p;
        }
    }
    // Fallback: OS data dir
    let proj = directories::ProjectDirs::from("com", "zerotrace", "ZeroTrace");
    if let Some(pd) = proj {
        let p = pd.data_local_dir().join("tools");
        let _ = fs::create_dir_all(&p);
        return p;
    }
    // Last resort: current dir
    PathBuf::from("tools")
}

/// Check common places for `smartctl`.
pub fn resolve_smartctl_path() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("ZT_SMARTCTL") {
        let p = PathBuf::from(v); if p.is_file() { return Some(p); }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let cands = [
                dir.join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" }),
                dir.join("tools").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" }),
                dir.join("resources").join("smartctl"),
                dir.join("resources").join("smartctl.exe"),
                dir.join("resources").join("tools").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" }),
                dir.join("resources").join("tools").join("windows").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" }),
                tools_dir().join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" }),
            ];
            for p in cands { if p.is_file() { return Some(p); } }
        }
    }
    which::which("smartctl").ok()
}

/// Best-effort: download `smartctl` if allowed and a URL is provided.
pub fn maybe_fetch_smartctl(url_override: Option<&str>) -> Option<PathBuf> {
    if std::env::var("ZT_AUTO_FETCH_DEPS").ok().as_deref() != Some("1") && url_override.is_none() && std::env::var("ZT_SMARTCTL_URL").is_err() {
        return None;
    }
    let url = url_override
        .map(|s| s.to_string())
        .or_else(|| std::env::var("ZT_SMARTCTL_URL").ok());
    let Some(url) = url else { return None; };

    let dest = tools_dir().join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" });
    if dest.is_file() { return Some(dest); }
    if let Err(e) = download_to(&url, &dest) {
        warn!(error=%e, url=%url, path=%dest.display(), "deps: smartctl download failed");
        return None;
    }
    make_executable(&dest);
    if dest.is_file() { Some(dest) } else { None }
}

/// Try to locate wkhtmltopdf in PATH or tools dir.
pub fn resolve_wkhtmltopdf_path() -> Option<PathBuf> {
    // Env override first
    if let Ok(v) = std::env::var("ZT_WKHTMLTOPDF_PATH") { let p = PathBuf::from(v); if p.is_file() { return Some(p);} }
    which::which(if cfg!(windows) { "wkhtmltopdf.exe" } else { "wkhtmltopdf" }).ok()
        .or_else(|| {
            let t = tools_dir().join(if cfg!(windows) { "wkhtmltopdf.exe" } else { "wkhtmltopdf" });
            if t.is_file() { Some(t) } else { None }
        })
}

/// Best-effort: download wkhtmltopdf from a direct binary URL.
pub fn maybe_fetch_wkhtmltopdf(url_override: Option<&str>) -> Option<PathBuf> {
    if std::env::var("ZT_AUTO_FETCH_DEPS").ok().as_deref() != Some("1") && url_override.is_none() && std::env::var("ZT_WKHTMLTOPDF_URL").is_err() {
        return None;
    }
    let url = url_override.map(|s| s.to_string()).or_else(|| std::env::var("ZT_WKHTMLTOPDF_URL").ok());
    let Some(url) = url else { return None; };
    let dest = tools_dir().join(if cfg!(windows) { "wkhtmltopdf.exe" } else { "wkhtmltopdf" });
    if dest.is_file() { return Some(dest); }
    if let Err(e) = download_to(&url, &dest) {
        warn!(error=%e, url=%url, path=%dest.display(), "deps: wkhtmltopdf download failed");
        return None;
    }
    make_executable(&dest);
    if dest.is_file() { Some(dest) } else { None }
}

/// Try to locate weasyprint.
pub fn resolve_weasyprint_path() -> Option<PathBuf> {
    which::which(if cfg!(windows) { "weasyprint.exe" } else { "weasyprint" }).ok()
        .or_else(|| {
            let t = tools_dir().join(if cfg!(windows) { "weasyprint.exe" } else { "weasyprint" });
            if t.is_file() { Some(t) } else { None }
        })
}

/// Best-effort: download weasyprint from a direct binary URL.
pub fn maybe_fetch_weasyprint(url_override: Option<&str>) -> Option<PathBuf> {
    if std::env::var("ZT_AUTO_FETCH_DEPS").ok().as_deref() != Some("1") && url_override.is_none() && std::env::var("ZT_WEASYPRINT_URL").is_err() {
        return None;
    }
    let url = url_override.map(|s| s.to_string()).or_else(|| std::env::var("ZT_WEASYPRINT_URL").ok());
    let Some(url) = url else { return None; };
    let dest = tools_dir().join(if cfg!(windows) { "weasyprint.exe" } else { "weasyprint" });
    if dest.is_file() { return Some(dest); }
    if let Err(e) = download_to(&url, &dest) {
        warn!(error=%e, url=%url, path=%dest.display(), "deps: weasyprint download failed");
        return None;
    }
    make_executable(&dest);
    if dest.is_file() { Some(dest) } else { None }
}

fn make_executable(_path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(mut perms) = fs::metadata(path).and_then(|m| Ok(m.permissions())) {
            let mode = perms.mode() | 0o755;
            let _ = perms.set_mode(mode);
            let _ = fs::set_permissions(path, perms);
        }
    }
}

/// Download a URL to a destination path using system tools.
fn download_to(url: &str, dest: &Path) -> anyhow::Result<()> {
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let tmp = dest.with_extension(".partial");

    #[cfg(windows)]
    {
        let script = format!(
            "[Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; Invoke-WebRequest -UseBasicParsing -Uri '{}' -OutFile '{}'",
            url.replace("'", "'"), tmp.display()
        );
        let status = Command::new("powershell.exe")
            .arg("-NoProfile")
            .arg("-ExecutionPolicy").arg("Bypass")
            .arg("-Command").arg(script)
            .status()?;
        if !status.success() { anyhow::bail!("Invoke-WebRequest failed: {}", status); }
    }

    #[cfg(not(windows))]
    {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
        let cmd = format!("curl -L --fail --silent --show-error '{}' -o '{}'", url.replace("'", "'"), tmp.display());
        let status = Command::new(shell).arg("-lc").arg(cmd).status()?;
        if !status.success() { anyhow::bail!("curl failed: {}", status); }
    }

    fs::rename(&tmp, dest)?;
    info!(url=%url, path=%dest.display(), "deps: downloaded");
    Ok(())
}
