//! Compliance mappings & profile loading.
//!
//! Loads default compliance mapping tables and profile hints from
//! `resources/compliance/{mappings.json,profiles.json}` with a fallback to
//! compile-time embedded copies. Provides helpers to map **features** to
//! standards (NIST/PCI/GDPR/HIPAA/etc.) and to read adaptive profiles.
//!
//! JSON schema (expected):
//! ```json
//! {
//!   "features": {
//!     "NIST_CLEAR": [{ "standard": "NIST 800-88", "clause": "Clear", "ref": "§2.3", "weight": 1.0 }],
//!     "VERIFY_PER_CHUNK": [{ "standard": "NIST 800-88", "clause": "Verify", "ref": "§5.4" }],
//!     "ATA_SECURE_ERASE": [{ "standard": "ATA", "clause": "SECURE ERASE", "ref": "ACS-4 7.7.1" }]
//!   },
//!   "standards": [{ "code": "NIST 800-88", "name": "NIST SP 800-88 Rev.1", "url": "..." }]
//! }
//! ```
//!
//! Profiles JSON is free-form for your UI (`resources/compliance/profiles.json`).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use log::warn;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, env, fs, path::{Path, PathBuf}};
use tracing::{debug, info, trace};

/// A citation mapping a feature to a standard clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Citation {
    /// e.g., "NIST 800-88", "PCI DSS", "GDPR".
    pub standard: String,
    /// Clause/section or control id (e.g., "Clear", "§2.3", "A.12.3").
    pub clause: String,
    /// Optional reference string or URL excerpt.
    #[serde(default)]
    pub r#ref: Option<String>,
    /// Optional weight (relevance).
    #[serde(default)]
    pub weight: Option<f32>,
}

/// Top-level mappings payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mappings {
    /// Map from feature name → list of citations.
    pub features: BTreeMap<String, Vec<Citation>>,
    /// Optional catalog of standards (code → name/url).
    #[serde(default)]
    pub standards: Vec<StandardMeta>,
}

/// Friendly metadata about a standard.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StandardMeta {
    /// Short code (e.g., "NIST 800-88").
    pub code: String,
    /// Expanded name.
    pub name: String,
    /// Optional canonical URL.
    #[serde(default)]
    pub url: Option<String>,
}

/// Adaptive profiles blob (opaque to engine; consumed by UI or profiles module).
pub type ProfilesJson = serde_json::Value;

/// In-memory store (mappings + profiles).
#[derive(Debug, Clone)]
pub struct ComplianceStore {
    /// Feature → citations.
    pub mappings: Mappings,
    /// Profiles payload (opaque).
    pub profiles: ProfilesJson,
}

impl ComplianceStore {
    /// Load mappings + profiles from `ZT_RESOURCES_DIR/compliance` or embed.
    pub fn load() -> anyhow::Result<Self> {
        let base = resources_base();
        let mappings = load_json(base.as_deref(), "mappings.json")
            .and_then(|v| serde_json::from_value::<Mappings>(v).map_err(anyhow::Error::from))
            .or_else(|e| {
                warn!("compliance: external mappings.json not found or invalid: {}", e);
                serde_json::from_str::<Mappings>(EMBED_MAPPINGS).map_err(anyhow::Error::from)
            })?;
        let profiles = load_json(base.as_deref(), "profiles.json")
            .or_else(|e| {
                warn!("compliance: external profiles.json not found or invalid: {}", e);
                serde_json::from_str::<serde_json::Value>(EMBED_PROFILES).map_err(anyhow::Error::from)
            })?;

        info!("compliance: store loaded features={} standards={}", mappings.features.len(), mappings.standards.len());
        Ok(Self { mappings, profiles })
    }

    /// Map a set of feature strings into citations (deduplicated, stable order).
    pub fn map_features<'a>(&self, features: impl IntoIterator<Item = &'a str>) -> Vec<Citation> {
        let mut out: Vec<Citation> = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for f in features {
            if let Some(list) = self.mappings.features.get(f) {
                for c in list {
                    let key = format!("{}|{}|{}", c.standard, c.clause, c.r#ref.as_deref().unwrap_or(""));
                    if seen.insert(key) {
                        out.push(c.clone());
                    }
                }
                trace!(feature=%f, mapped=%list.len(), "compliance: feature mapped");
            } else {
                trace!(feature=%f, "compliance: feature not found");
            }
        }
        out
    }
}

/* ---------- resource helpers ---------- */

/// Try `ZT_RESOURCES_DIR/compliance/<file>` then fallback to embedded.
fn load_json(base: Option<&Path>, file: &str) -> anyhow::Result<serde_json::Value> {
    if let Some(b) = base {
        let p = b.join("compliance").join(file);
        if p.exists() {
            let bytes = fs::read(&p)?;
            let v: serde_json::Value = serde_json::from_slice(&bytes)?;
            return Ok(v);
        }
    }
    // fallback handled by caller with embedded defaults
    anyhow::bail!("resource not found: {}", file)
}

/// Base directory for resources if `ZT_RESOURCES_DIR` is set; otherwise `None`.
fn resources_base() -> Option<PathBuf> {
    if let Ok(dir) = env::var("ZT_RESOURCES_DIR") {
        let p = PathBuf::from(dir);
        debug!(path=%p.display(), "compliance: ZT_RESOURCES_DIR");
        Some(p)
    } else {
        None
    }
}

/* ---------- embedded defaults ---------- */

const EMBED_MAPPINGS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../resources/compliance/mappings.json"
));
const EMBED_PROFILES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../resources/compliance/profiles.json"
));
