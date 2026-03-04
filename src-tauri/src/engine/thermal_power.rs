//! Thermal & power-aware throttling.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use tracing::warn;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

// ---- Optional: make Duration serializable in config/advice ----
use serde_with::{serde_as, DurationSeconds};

use crate::fs::devices::enumerate_devices;
use tauri::{AppHandle, Emitter};

/// Throttle configuration and state.
#[serde_as]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThrottleConfig {
    /// Max comfortable drive temperature (C). If exceeded → sleep.
    pub max_temp_c: f32,
    /// Sleep duration when too hot.
    #[serde_as(as = "DurationSeconds<u64>")]
    pub cool_sleep: Duration,
    /// Minimum chunk size allowed (bytes).
    pub min_chunk: usize,
    /// Maximum chunk size allowed (bytes).
    pub max_chunk: usize,
    /// Require AC power for long erasures.
    pub require_ac: bool,
}

impl Default for ThrottleConfig {
    fn default() -> Self {
        Self {
            max_temp_c: 70.0,
            cool_sleep: Duration::from_secs(10),
            min_chunk: 1 * 1024 * 1024,
            max_chunk: 8 * 1024 * 1024,
            require_ac: false,
        }
    }
}

/// Advisory output.
#[serde_as]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThrottleAdvice {
    /// Recommended chunk size (caller may adopt).
    pub advised_chunk: usize,
    /// Optional sleep to cool down.
    #[serde_as(as = "Option<DurationSeconds<u64>>")]
    pub sleep: Option<Duration>,
    /// Human note for logs/UI.
    pub note: String,
}

/// Controller that caches recent telemetry reads to avoid heavy polling.
pub struct ThrottleController {
    cfg: ThrottleConfig,
    last_poll: Option<Instant>,
    last_temp: Option<f32>,
}

impl ThrottleController {
    /// Create a new controller with the given config.
    pub fn new(cfg: ThrottleConfig) -> Self {
        Self { cfg, last_poll: None, last_temp: None }
    }

    /// Possibly sleep and return advice on chunk sizing.
    ///
    /// `drive_hint` may be `/dev/nvme0n1` etc.; if `None`, we use highest temp seen.
    pub fn maybe_throttle(&mut self, drive_hint: Option<&str>, current_chunk: usize) -> ThrottleAdvice {
        let temp = self.read_temp(drive_hint);
        let on_ac = self.on_ac_power();

        // Base advised chunk: clamp to [min,max]
        let mut advised = current_chunk.clamp(self.cfg.min_chunk, self.cfg.max_chunk);
        let mut note = String::new();
        let mut sleep = None;

        if self.cfg.require_ac && !on_ac {
            note.push_str("on_battery; ");
            advised = advised.min(self.cfg.min_chunk);
            sleep = Some(Duration::from_secs(2));
        }

        if let Some(t) = temp {
            if t >= self.cfg.max_temp_c {
                note.push_str(&format!("hot:{t}C; "));
                sleep = Some(self.cfg.cool_sleep);
                advised = advised.min(self.cfg.min_chunk);
                warn!(temp_c = t, "thermal: hot, cooling");
            }
        }

        if note.is_empty() {
            note.push_str("ok");
        }
        ThrottleAdvice { advised_chunk: advised, sleep, note }
    }

    fn read_temp(&mut self, drive_hint: Option<&str>) -> Option<f32> {
        // Poll at most every 3 seconds
        let now = Instant::now();
        if let Some(last) = self.last_poll {
            if now.duration_since(last) < Duration::from_secs(3) {
                return self.last_temp;
            }
        }

        let mut best: Option<f32> = None;
        for d in enumerate_devices() {
            if let Some(h) = d.health {
                if let Some(tc) = h.temp_c {
                    if drive_hint.map(|h| d.path.contains(h)).unwrap_or(true) {
                        best = Some(best.map(|b| b.max(tc)).unwrap_or(tc));
                    }
                }
            }
        }

        self.last_poll = Some(now);
        self.last_temp = best;
        best
    }

    /// Public method kept stable for callers.
    pub fn on_ac_power(&mut self) -> bool {
        on_ac_power_impl()
    }
}

// ---- Safe, cross-platform implementation (no `unsafe`) ----

#[cfg(target_os = "linux")]
fn on_ac_power_impl() -> bool {
    use std::{fs, path::Path};
    let base = Path::new("/sys/class/power_supply");
    if let Ok(entries) = fs::read_dir(base) {
        let mut saw_ac = false;
        for e in entries.flatten() {
            let p = e.path();
            let ty = fs::read_to_string(p.join("type")).unwrap_or_default();
            let ty = ty.trim();

            if ty == "Mains" || ty == "AC" {
                saw_ac = true;
                if let Ok(s) = fs::read_to_string(p.join("online")) {
                    if s.trim() == "1" {
                        return true;
                    }
                }
            }
            if ty == "Battery" {
                if let Ok(s) = fs::read_to_string(p.join("status")) {
                    if s.trim().eq_ignore_ascii_case("charging") {
                        return true;
                    }
                }
            }
        }
        // If we saw an AC device and it wasn't online, assume battery; if we didn't see AC, assume desktop (AC).
        return !saw_ac || false;
    }
    true
}

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
fn on_ac_power_impl() -> bool {
    use battery::{Manager, State};

    // If we can't read power info, default to AC (desktop scenarios).
    let manager = match Manager::new() {
        Ok(m) => m,
        Err(_) => return true,
    };

    let mut saw_battery = false;
    let mut on_ac = false;

    if let Ok(iter) = manager.batteries() {
        for b in iter.flatten() {
            saw_battery = true;
            match b.state() {
                State::Charging | State::Full => {
                    // Charging or full (typically plugged in)
                    on_ac = true;
                    break;
                }
                State::Discharging => { /* on battery */ }
                _ => { /* Unknown/Empty — ignore */ }
            }
        }
    }

    // If no battery is present (desktops), assume AC.
    if !saw_battery { true } else { on_ac }
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn on_ac_power_impl() -> bool { true }


#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn on_ac_power_impl() -> bool { true }

/// Start a lightweight telemetry publisher that emits periodic thermals/power events to the UI.
pub fn start_telemetry_publisher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        use serde_json::json;
        use tokio::time::{sleep, Duration};
        let mut ctrl = ThrottleController::new(ThrottleConfig::default());
        loop {
            // Thermals: collect any devices that expose temp
            let mut samples = Vec::new();
            for d in enumerate_devices() {
                if let Some(h) = d.health.as_ref() {
                    if let Some(tc) = h.temp_c {
                        samples.push(json!({
                            "deviceId": d.path,
                            "tempC": tc,
                            "ts": chrono::Utc::now().timestamp_millis(),
                        }));
                    }
                }
            }
            if !samples.is_empty() {
                let _ = app.emit("device-thermals", samples.clone());
            }

            let on_ac = ctrl.on_ac_power();
            let _ = app.emit("power-state", json!({ "onAc": on_ac, "ts": chrono::Utc::now().timestamp_millis() }));

            sleep(Duration::from_secs(5)).await;
        }
    });
}
