//! ZeroTrace — centralized API error type.
//!
//! Errors are serializable for clean IPC surfaces and logged with context.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use serde::Serialize;

/// Structured API error returned by commands.
///
/// - `code` is a stable machine string.
/// - `message` is human-readable (safe for UI).
#[derive(Debug, Serialize)]
pub struct ApiError {
    /// Stable machine code (e.g., `IO`, `SQLITE`, `INVALID_INPUT`).
    pub code: &'static str,
    /// Human message (safe for UI).
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl ApiError {
    /// Invalid user input.
    pub fn invalid_input(msg: impl Into<String>) -> Self {
        Self { code: "INVALID_INPUT", message: msg.into() }
    }
    #[allow(dead_code)]
    /// Not found.
    pub fn not_found(msg: impl Into<String>) -> Self {
        Self { code: "NOT_FOUND", message: msg.into() }
    }
}

/* ---- Conversions ---- */

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        Self { code: "ANYHOW", message: e.to_string() }
    }
}
impl From<std::io::Error> for ApiError {
    fn from(e: std::io::Error) -> Self {
        Self { code: "IO", message: e.to_string() }
    }
}
impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        Self { code: "SQLITE", message: e.to_string() }
    }
}
impl From<serde_json::Error> for ApiError {
    fn from(e: serde_json::Error) -> Self {
        Self { code: "SERDE_JSON", message: e.to_string() }
    }
}
