//! Device enumeration + SMART/temperature collection.
//!
//! Strategy:
//! 1) If `smartctl` exists (env `ZT_SMARTCTL` or PATH), prefer it for an
//!    authoritative device list (including NVMe/USB) and rich telemetry.
//! 2) Else, fallback to platform-native heuristics:
//!    - Linux: scan `/sys/block/*` and read minimal attributes.
//!    - All OS: supplement from `sysinfo::Disks` for visibility.
//!
//! Notes:
//! - Running `smartctl` may require elevated privileges on some OS/targets.
//! - We parse conservatively; unparsed fields stay `None`.
//! - No `unsafe`. Heavy lifting delegated to external tools or stable APIs.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use chrono::Utc;
use std::collections::HashSet;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::Command,
    str::FromStr,
};
use sysinfo::Disks;
use tracing::{debug, info, instrument, trace, warn};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

// Warn only once per process when smartctl is missing or scan is empty.
static SMARTCTL_FALLBACK_WARNED: AtomicBool = AtomicBool::new(false);
static SMARTCTL_USED_INFO: AtomicBool = AtomicBool::new(false);
fn warn_smartctl_fallback_once() {
    if !SMARTCTL_FALLBACK_WARNED.swap(true, Ordering::Relaxed) {
        warn!("devices: smartctl unavailable or scan empty — falling back");
    } else {
        // reduce noise on periodic refreshes
        trace!("devices: continuing without smartctl (fallback mode)");
    }
}

fn info_smartctl_used_once(tool: &Path, kind: &str) {
    if !SMARTCTL_USED_INFO.swap(true, Ordering::Relaxed) {
        info!(tool = %tool.display(), "devices: using smartctl ({kind})");
    } else {
        trace!(tool = %tool.display(), "devices: using smartctl (suppressed)");
    }
}

// Warn only once per device for smartctl parse failures.
static SMARTCTL_PARSE_WARNED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
fn warn_smartctl_parse_once(dev: &Path, err: &anyhow::Error) {
    let key = dev.to_string_lossy().to_string();
    let set = SMARTCTL_PARSE_WARNED.get_or_init(|| Mutex::new(HashSet::new()));
    let mut guard = set.lock().unwrap_or_else(|p| p.into_inner());
    if guard.insert(key) {
        warn!(device = %dev.display(), error = %err, "devices: smartctl parse failed");
    } else {
        trace!(device = %dev.display(), "devices: smartctl parse failed (suppressed)");
    }
}

/// Logical bus / transport hint.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum Bus {
    /// Serial ATA / PATA.
    Ata,
    /// NVMe.
    Nvme,
    /// SCSI/SAS/USB-SCSI.
    Scsi,
    /// USB (best-effort identification).
    Usb,
    /// Unknown / not parsed.
    Unknown,
}

/// Device health summary from SMART, if available.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Health {
    /// `PASSED`, `FAILED`, or other tool text.
    pub overall: String,
    /// Current drive temperature in Celsius (if parsed).
    pub temp_c: Option<f32>,
    /// Power-on hours (if parsed).
    pub power_on_hours: Option<u64>,
    /// Wearout / Percentage used (NVMe) if parsed.
    pub percent_used: Option<u8>,
}

/// A physical device (not a mounted filesystem), best-effort metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// OS path to the device (e.g., `/dev/sda`, `\\.\PhysicalDrive0`).
    pub path: String,
    /// Optional model string.
    pub model: Option<String>,
    /// Optional serial number (redacted in UI if desired).
    pub serial: Option<String>,
    /// Bytes the device reports (if discoverable).
    pub size_bytes: Option<u128>,
    /// Logical sector size (bytes).
    pub sector_size: Option<u32>,
    /// Likely transport.
    pub bus: Bus,
    /// Removability hint.
    pub removable: Option<bool>,
    /// Health telemetry (SMART).
    pub health: Option<Health>,
}

/// Enumerate physical storage devices with best-effort SMART/temps.
///
/// Uses `smartctl` if found; otherwise falls back to platform heuristics.
#[instrument(skip_all)]
pub fn enumerate_devices() -> Vec<DeviceInfo> {
    if let Some(smartctl) = locate_smartctl() {
        info_smartctl_used_once(&smartctl, "auto");
        if let Ok(list) = smartctl_scan(&smartctl) {
            let mut out = Vec::new();
            for dev in list {
                match smartctl_all(&smartctl, &dev) {
                    Ok(info) => {
                        trace!(device = %dev.display(), "devices: parsed smartctl");
                        out.push(info);
                    }
                    Err(e) => {
                        warn_smartctl_parse_once(&dev, &e);
                        // Fall back to minimal info
                        out.push(DeviceInfo {
                            path: dev.to_string_lossy().to_string(),
                            model: None,
                            serial: None,
                            size_bytes: None,
                            sector_size: None,
                            bus: Bus::Unknown,
                            removable: None,
                            health: None,
                        });
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }

    warn_smartctl_fallback_once();
    return fallback_enumerate();

    warn!("devices: smartctl unavailable or scan empty — falling back");
    fallback_enumerate()
}

/// Improved variant that can use a bundled smartctl hint and a stronger Windows fallback.
#[allow(dead_code)]
pub fn enumerate_devices_with_hint(hint: Option<&Path>) -> Vec<DeviceInfo> {
    if let Some(smartctl) = locate_smartctl_any(hint) {
        info_smartctl_used_once(&smartctl, "hint/auto");
        if let Ok(list) = smartctl_scan(&smartctl) {
            let mut out = Vec::new();
            for dev in list {
                match smartctl_all(&smartctl, &dev) {
                    Ok(info) => out.push(info),
                    Err(e) => {
                        warn_smartctl_parse_once(&dev, &e);
                        out.push(DeviceInfo {
                            path: dev.to_string_lossy().to_string(),
                            model: None,
                            serial: None,
                            size_bytes: None,
                            sector_size: None,
                            bus: Bus::Unknown,
                            removable: None,
                            health: None,
                        });
                    }
                }
            }
            if !out.is_empty() { return out; }
        }
    }
    fallback_enumerate_improved()
}

/// Try multiple places for a bundled smartctl without requiring PATH.
fn locate_smartctl_any(hint: Option<&Path>) -> Option<PathBuf> {
    if let Some(h) = hint { if h.is_file() { return Some(h.to_path_buf()); } }
    if let Ok(v) = std::env::var("ZT_SMARTCTL") {
        let p = PathBuf::from(v);
        if p.is_file() { return Some(p); }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let cands = [
                dir.join("smartctl.exe"), dir.join("smartctl"),
                dir.join("tools").join("smartctl.exe"), dir.join("tools").join("smartctl"),
                dir.join("resources").join("smartctl.exe"), dir.join("resources").join("smartctl"),
                dir.join("resources").join("tools").join("smartctl.exe"),
                dir.join("resources").join("tools").join("smartctl"),
            ];
            for p in cands { if p.is_file() { return Some(p); } }
        }
    }
    if let Some(p) = crate::deps::resolve_smartctl_path() { return Some(p); }
    which::which("smartctl").ok().or_else(|| crate::deps::maybe_fetch_smartctl(None))
}

/// Improved fallback: on Windows prefer WMI physical disk list; otherwise defer to existing fallback.
fn fallback_enumerate_improved() -> Vec<DeviceInfo> {
    #[cfg(target_os = "windows")]
    {
        // 1) Prefer physical disks from WMI. If we have any, return only those
        let phys = enumerate_windows_wmi();
        if !phys.is_empty() {
            let mut out = phys;
            dedup_devices_by_path(&mut out);
            return out;
        }
        // 2) Else build a logical view from drive letters only (avoid sysinfo duplicates)
        let mut out: Vec<DeviceInfo> = enumerate_windows_drive_letters();
        dedup_devices_by_path(&mut out);
        return out;
    }
    // Non-Windows: keep original behavior
    fallback_enumerate()
}

#[cfg(target_os = "windows")]
fn super_fallback_append_sysinfo(out: &mut Vec<DeviceInfo>) {
    merge_sysinfo_disks(out);
}

#[cfg(not(target_os = "windows"))]
fn super_fallback_append_sysinfo(_out: &mut Vec<DeviceInfo>) { }

#[cfg(target_os = "windows")]
fn enumerate_windows_wmi() -> Vec<DeviceInfo> {
    #[derive(serde::Deserialize)]
    struct WinDisk {
        #[serde(rename = "DeviceID")] device_id: Option<String>,
        #[serde(rename = "Model")] model: Option<String>,
        #[serde(rename = "SerialNumber")] serial: Option<String>,
        #[serde(rename = "Size")] size: Option<u64>,
        #[serde(rename = "InterfaceType")] interface_type: Option<String>,
        #[serde(rename = "PNPDeviceID")] pnp: Option<String>,
    }

    let mut out = Vec::new();
    // Try in current thread first
    let mut list: Vec<WinDisk> = Vec::new();
    match wmi::COMLibrary::new() {
        Ok(com) => {
            if let Ok(wmi_con) = wmi::WMIConnection::new(com.into()) {
                if let Ok(v) = wmi_con.raw_query::<WinDisk>("SELECT DeviceID,Model,SerialNumber,Size,InterfaceType,PNPDeviceID FROM Win32_DiskDrive") {
                    list = v;
                }
            }
        }
        Err(e) => {
            // Common on GUI threads with a different COM model; retry on a fresh thread.
            warn!(error=%e, "devices: COM init failed (will retry on worker)");
            if let Ok(handle) = std::thread::spawn(|| {
                let mut out: Vec<WinDisk> = Vec::new();
                if let Ok(com) = wmi::COMLibrary::new() {
                    if let Ok(wmi_con) = wmi::WMIConnection::new(com.into()) {
                        if let Ok(v) = wmi_con.raw_query::<WinDisk>("SELECT DeviceID,Model,SerialNumber,Size,InterfaceType,PNPDeviceID FROM Win32_DiskDrive") {
                            out = v;
                        }
                    }
                }
                out
            }).join() {
                list = handle;
            }
        }
    }

    for d in list.into_iter() {
        let it = d.interface_type.as_deref().unwrap_or("").to_ascii_uppercase();
        let pnp = d.pnp.as_deref().unwrap_or("").to_ascii_uppercase();
        let bus = if it.contains("NVME") || pnp.contains("NVME") { Bus::Nvme }
            else if it.contains("IDE") || it.contains("ATA") || it.contains("SATA") { Bus::Ata }
            else if it.contains("SCSI") || it.contains("SAS") { Bus::Scsi }
            else if it.contains("USB") { Bus::Usb } else { Bus::Unknown };

        out.push(DeviceInfo {
            path: d.device_id.unwrap_or_else(|| "\\\\.\\PhysicalDrive?".into()),
            model: d.model,
            serial: d.serial,
            size_bytes: d.size.map(|x| x as u128),
            sector_size: None,
            bus,
            removable: None,
            health: None,
        });
    }
    // Do NOT append logical disks here; they are handled in the fallback layer only
    // when WMI physical enumeration fails.

    out
}

#[cfg(target_os = "windows")]
fn enumerate_windows_drive_letters() -> Vec<DeviceInfo> {
    use std::path::Path;
    let mut out = Vec::new();
    for i in 0..26u8 {
        let letter = (b'A' + i) as char;
        let root = format!("{}:\\", letter);
        if Path::new(&root).exists() {
            out.push(DeviceInfo {
                path: root,
                model: None,
                serial: None,
                size_bytes: None,
                sector_size: None,
                bus: Bus::Unknown,
                removable: None,
                health: None,
            });
        }
    }
    out
}

#[cfg(target_os = "windows")]
fn normalize_path_key(p: &str) -> String {
    // Uppercase, backslashes, and ensure trailing backslash for root letters
    let mut s = p.replace('/', "\\").to_uppercase();
    if s.len() == 2 && s.ends_with(':') { s.push_str("\\"); }
    s
}

#[cfg(target_os = "windows")]
fn dedup_devices_by_path(devs: &mut Vec<DeviceInfo>) {
    let mut seen: HashSet<String> = HashSet::new();
    devs.retain(|d| {
        let key = normalize_path_key(&d.path);
        if seen.contains(&key) { return false; }
        seen.insert(key);
        true
    });
}

#[cfg(not(target_os = "windows"))]
fn dedup_devices_by_path(_devs: &mut Vec<DeviceInfo>) {}

/// Try to locate `smartctl` via env or PATH.
fn locate_smartctl() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("ZT_SMARTCTL") {
        let p = PathBuf::from(v);
        if p.is_file() { return Some(p); }
    }
    if let Ok(p) = which::which("smartctl") { return Some(p); }
    // Optional: try to fetch if allowed (non-fatal on failure)
    if let Some(p) = crate::deps::maybe_fetch_smartctl(None) { return Some(p); }
    None
}

/// Run `smartctl --scan-open` to get canonical device paths.
fn smartctl_scan(smartctl: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let out = Command::new(smartctl)
        .arg("--scan-open")
        .output()?;
    if !out.status.success() {
        anyhow::bail!("smartctl --scan-open failed: {}", out.status);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut devs = Vec::new();
    for line in text.lines() {
        // Format: "/dev/nvme0 -d nvme # NVMe device"
        // or: "\\.\PhysicalDrive0 -d ata # ..."
        let part = line.split('#').next().unwrap_or("").trim();
        if part.is_empty() {
            continue;
        }
        let path_str = part.split_whitespace().next().unwrap_or("");
        if !path_str.is_empty() {
            devs.push(PathBuf::from(path_str));
        }
    }
    Ok(devs)
}

/// Run `smartctl -a <dev>` and parse essentials.
fn smartctl_all(smartctl: &Path, dev: &Path) -> anyhow::Result<DeviceInfo> {
    let out = Command::new(smartctl).args(["-a", dev.to_str().unwrap()]).output()?;
    if !out.status.success() {
        anyhow::bail!("smartctl -a failed: {}", out.status);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    parse_smartctl(dev, &text)
}

/// Parse select fields from `smartctl -a` output.
fn parse_smartctl(dev: &Path, text: &str) -> anyhow::Result<DeviceInfo> {
    let re_kv = Regex::new(r"(?m)^(?P<key>[A-Za-z0-9 _\-/\(\)%]+)\s*:\s*(?P<val>.+)$")?;
    let mut model = None;
    let mut serial = None;
    let mut size_bytes: Option<u128> = None;
    let mut sector_size: Option<u32> = None;
    let mut bus = Bus::Unknown;
    let mut temp_c = None;
    let mut overall = None;
    let mut poh = None;
    let mut percent_used = None;

    for caps in re_kv.captures_iter(text) {
        let k = caps.name("key").unwrap().as_str().trim();
        let v = caps.name("val").unwrap().as_str().trim();
        match k {
            "Device Model" | "Model Number" => model = Some(v.to_string()),
            "Serial Number" | "Serial number" => serial = Some(v.to_string()),
            "User Capacity" => {
                // e.g., "1,000,204,886,016 bytes [1.00 TB]"
                if let Some(bytes_str) = v.split("bytes").next() {
                    let digits: String = bytes_str.chars().filter(|c| c.is_ascii_digit()).collect();
                    if let Ok(num) = digits.parse::<u128>() {
                        size_bytes = Some(num);
                    }
                }
            }
            "Sector Size" | "Sector Sizes" => {
                // e.g., "512 bytes logical/physical"
                if let Some(b) = v.split_whitespace().next() {
                    if let Ok(n) = u32::from_str(b) {
                        sector_size = Some(n);
                    }
                }
            }
            "Rotation Rate" => {
                if v.contains("Solid State Device") {
                    // ATA SSD hint; leave sector size detection as-is.
                }
            }
            "SATA Version is" | "Transport protocol" => {
                if v.to_ascii_lowercase().contains("nvme") {
                    bus = Bus::Nvme
                } else if v.to_ascii_lowercase().contains("sata") || v.to_ascii_lowercase().contains("ata") {
                    bus = Bus::Ata
                } else if v.to_ascii_lowercase().contains("scsi") || v.to_ascii_lowercase().contains("sas") {
                    bus = Bus::Scsi
                } else if v.to_ascii_lowercase().contains("usb") {
                    bus = Bus::Usb
                }
            }
            "Temperature_Celsius" | "Temperature" | "Current Drive Temperature" => {
                // Patterns vary; fish the first number
                let num: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
                if let Ok(n) = u32::from_str(&num) {
                    temp_c = Some(n as f32);
                }
            }
            "Power_On_Hours" | "Power on Hours" => {
                let num: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
                if let Ok(n) = u64::from_str(&num) {
                    poh = Some(n);
                }
            }
            "Percent Used" | "Media Wearout Indicator" => {
                // NVMe: "Percent Used: 8%"
                let num: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
                if let Ok(n) = u8::from_str(&num) {
                    percent_used = Some(n);
                }
            }
            _ => {}
        }
    }

    // Overall health (two common variants)
    if let Some(line) = text.lines().find(|l| l.contains("overall-health")) {
        // "SMART overall-health self-assessment test result: PASSED"
        if let Some(v) = line.split(':').nth(1) {
            overall = Some(v.trim().to_string());
        }
    } else if let Some(line) = text.lines().find(|l| l.contains("SMART Health Status")) {
        // "SMART Health Status: OK"
        if let Some(v) = line.split(':').nth(1) {
            overall = Some(v.trim().to_string());
        }
    }

    let health = overall.map(|o| Health {
        overall: o,
        temp_c,
        power_on_hours: poh,
        percent_used,
    });

    Ok(DeviceInfo {
        path: dev.to_string_lossy().to_string(),
        model,
        serial,
        size_bytes,
        sector_size,
        bus,
        removable: None, // smartctl doesn't report; can be refined by fallback merge.
        health,
    })
}

/// Fallback enumeration (no SMART).
fn fallback_enumerate() -> Vec<DeviceInfo> {
    #[cfg(target_os = "linux")]
    {
        let mut out = enumerate_sys_block();
        // supplement with sysinfo disk names to improve visibility
        merge_sysinfo_disks(&mut out);
        return out;
    }
    // Non-Linux: sysinfo only (partitions); still useful surface in UI.
    let mut out = Vec::new();
    merge_sysinfo_disks(&mut out);
    out
}

#[cfg(target_os = "linux")]
fn enumerate_sys_block() -> Vec<DeviceInfo> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/block") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            // Filter physical-ish block names
            if !(name.starts_with("sd") || name.starts_with("nvme") || name.starts_with("mmcblk")) {
                continue;
            }
            let base = e.path();
            let dev_path = if name.starts_with("nvme") {
                format!("/dev/{name}")
            } else {
                format!("/dev/{}", name)
            };
            let size_bytes = read_to_string_trim(base.join("size"))
                .and_then(|s| s.parse::<u128>().ok())
                .map(|sectors| sectors * 512);
            let sector_size = read_to_string_trim(base.join("queue/hw_sector_size"))
                .and_then(|s| s.parse::<u32>().ok());
            let model = read_to_string_trim(base.join("device/model"));
            let serial = read_to_string_trim(base.join("device/serial"));
            let removable = read_to_string_trim(base.join("removable"))
                .and_then(|s| if s == "1" { Some(true) } else if s == "0" { Some(false) } else { None });

            out.push(DeviceInfo {
                path: dev_path,
                model,
                serial,
                size_bytes,
                sector_size,
                bus: if name.starts_with("nvme") { Bus::Nvme } else { Bus::Ata },
                removable,
                health: None,
            });
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn read_to_string_trim(p: PathBuf) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

fn merge_sysinfo_disks(devs: &mut Vec<DeviceInfo>) {
    // Build the disks list already refreshed
    let disks = Disks::new_with_refreshed_list();

    // Simple timestamp for logs
    let when = Utc::now().to_rfc3339();

    for d in disks.list() {
        let name = d.name().to_string_lossy().into_owned();
        let mp   = d.mount_point().to_string_lossy().into_owned();
        let kind = format!("{:?}", d.kind());

        debug!(time=%when, disk=%name, mount=%mp, kind=%kind, "devices: sysinfo disk");

        // Try to merge into an existing device by prefix heuristic
        if let Some(existing) = devs.iter_mut().find(|x| name.contains(&x.path) || x.path.contains(&name)) {
            trace!(device=%existing.path, disk=%name, "devices: matched sysinfo");
        } else {
            devs.push(DeviceInfo {
                path: name,
                model: None,
                serial: None,
                size_bytes: Some(d.total_space() as u128),
                sector_size: None,
                bus: Bus::Unknown,
                removable: None,
                health: None,
            });
        }
    }
}
