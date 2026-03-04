//! PDF report & certificate generation using **Handlebars** templates,
//! with graceful fallback to the minimal `printpdf` generators.
//!
//! Template discovery order:
//! 1) `$ZT_RESOURCES_DIR/report-templates/*.hbs`
//! 2) Bundled resources (`resources/report-templates/*.hbs`) via `include_str!`
//!
//! HTML→PDF conversion order:
//! 1) `$ZT_WKHTMLTOPDF_PATH` if set
//! 2) `wkhtmltopdf` on PATH
//! 3) `weasyprint` on PATH
//! 4) Fallback: minimal PDF via `printpdf` (no HTML styling)
//!
//! Exposed fns:
//! - `generate_job_report_pdf_templated(...)`
//! - `generate_signed_certificate_with_template(...)`

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::compliance::attest::{Attestation, canonical_json};
use crate::state::db;
use crate::utils::time::now_utc_rfc3339;
use base64::{engine::general_purpose::STANDARD, Engine as _};

use anyhow::Context;
use handlebars::Handlebars;
use printpdf::*;
use serde_json::json;
use std::io::BufWriter;
use std::{
    env,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tracing::{info, warn};

const EMBED_REPORT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../resources/report-templates/report.hbs"
));
const EMBED_CERT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../resources/report-templates/certificate.hbs"
));
const EMBED_HEADER: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../resources/report-templates/partials/header.hbs"
));

fn write_minimal_job_pdf(ctx: &serde_json::Value, out: &Path) -> anyhow::Result<()> {
    let (doc, page1, layer1) =
        PdfDocument::new("ZeroTrace Job Report", Mm(210.0), Mm(297.0), "Layer 1");
    let layer = doc.get_page(page1).get_layer(layer1);
    let font = doc.add_builtin_font(BuiltinFont::Helvetica)?;
    let font_bold = doc.add_builtin_font(BuiltinFont::HelveticaBold)?;

    layer.use_text("ZeroTrace Job Report (fallback)", 16.0, Mm(20.0), Mm(270.0), &font_bold);

    let job = &ctx["job"];
    let lines = vec![
        format!("Job ID: {}", job.get("id").and_then(|v| v.as_str()).unwrap_or("-")),
        format!("Name: {}", job.get("name").and_then(|v| v.as_str()).unwrap_or("-")),
        format!("Status: {}", job.get("status").and_then(|v| v.as_str()).unwrap_or("-")),
        format!("Run Count: {}", job.get("run_count").and_then(|v| v.as_u64()).unwrap_or(0)),
        format!("First Log: {}", job.get("first_log").and_then(|v| v.as_str()).unwrap_or("-")),
        format!("Last Log: {}", job.get("last_log").and_then(|v| v.as_str()).unwrap_or("-")),
        format!("Total Log Rows: {}", job.get("total_log_rows").and_then(|v| v.as_u64()).unwrap_or(0)),
        format!("Generated: {}", job.get("generated_utc").and_then(|v| v.as_str()).unwrap_or("-")),
    ];

    let mut y = 252.0;
    for l in lines {
        layer.use_text(l, 10.0, Mm(20.0), Mm(y), &font);
        y -= 6.0;
    }

    if let Some(parent) = out.parent() { std::fs::create_dir_all(parent)?; }
    let f = std::fs::File::create(out)?;
    let mut buf = std::io::BufWriter::new(f);
    doc.save(&mut buf)?;
    Ok(())
}


/// Render a Job Report with Handlebars template. Falls back to the minimal
/// `printpdf` generator if an HTML→PDF converter is not found.
pub fn generate_job_report_pdf_templated(
    pool: &db::DbPool,
    job_id: &str,
    output_path: &Path,
) -> anyhow::Result<()> {
    let ctx = build_job_context(pool, job_id)?;
    if let Some(html) = render_template("report", &ctx)? {
        html_to_pdf(&html, output_path)?;
        info!(%job_id, path=%output_path.display(), "reports: templated job PDF generated");
        return Ok(());
    }

    // Fallback: minimal PDF (previous behavior)
    write_minimal_job_pdf(&ctx, output_path)
}

/// Render a **signed** certificate via template. This signs the canonical
/// attestation JSON (Ed25519), then injects the signature + pubkey into the
/// template. Also persists a `certs` row in SQLite.
pub fn generate_signed_certificate_with_template(
    pool: &db::DbPool,
    att: &Attestation,
    output_path: &Path,
    key_path: Option<&Path>,
) -> anyhow::Result<()> {
    // Sign attestation canon
    let payload = serde_json::to_vec(&canonical_json(att))?;
    let (pk_hex, sig_hex, pem_chain) = sign_ed25519(&payload, key_path)?;

    // Store in DB (like the earlier certificate module)
    let cert_id = uuid::Uuid::new_v4().to_string();
    crate::state::db::with_conn(pool, |c| {
        c.execute(
            r#"
        INSERT INTO certs (id, job_id, created_utc, cert_pem, chain_pem, meta_json)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6)
        "#,
            rusqlite::params![
                &cert_id,
                &att.job_id,
                now_utc_rfc3339(),
                serde_json::to_string(&json!({
                    "public_key_hex": pk_hex,
                    "signature_hex": sig_hex
                }))?,
                pem_chain,
                serde_json::to_string(&json!({
                    "run_id": att.run_id,
                    "algorithm": att.algorithm,
                    "plan_fingerprint_b3": att.plan_fingerprint_b3
                }))?,
            ],
        )?;
        Ok::<_, anyhow::Error>(())
    })?;

    // Render via Handlebars if possible
    let mut ctx = serde_json::to_value(att).unwrap_or(json!({}));
    // extend with signature bundle
    if let Some(obj) = ctx.as_object_mut() {
        obj.insert("signature_hex".into(), json!(sig_hex));
        obj.insert("public_key_hex".into(), json!(pk_hex));
        obj.insert("generated_utc".into(), json!(now_utc_rfc3339()));
    }

    if let Some(html) = render_template("certificate", &ctx)? {
        html_to_pdf(&html, output_path)?;
        info!(job_id=%att.job_id, run_id=%att.run_id, path=%output_path.display(), "reports: templated cert PDF generated");
        return Ok(());
    }

    // Fallback: minimal PDF if no template/converter
    write_minimal_cert_pdf(att, &pk_hex, &sig_hex, output_path)
}

/* ----------------------- Template loader & render ------------------------ */

struct Templates {
    report: String,
    certificate: String,
    header: String,
}

/// Try to load templates from disk (env override) or fallback to embedded.
fn load_templates() -> Templates {
    let from_env = env::var("ZT_RESOURCES_DIR").ok().map(PathBuf::from);
    let read = |base: &Path, rel: &str| -> Option<String> {
        let p = base.join("report-templates").join(rel);
        fs::read_to_string(&p).ok()
    };

    if let Some(base) = from_env {
        if let (Some(rep), Some(cert), Some(head)) = (
            read(&base, "report.hbs"),
            read(&base, "certificate.hbs"),
            read(&base, "partials/header.hbs"),
        ) {
            return Templates { report: rep, certificate: cert, header: head };
        }
    }

    // Bundled (compile-time) fallbacks
    Templates {
        report: EMBED_REPORT.to_string(),
        certificate: EMBED_CERT.to_string(),
        header: EMBED_HEADER.to_string(),
    }
}

/// Render a named template ("report" | "certificate") with partials, returning
/// Some(html) or None if rendering failed (caller will fallback).
fn render_template(name: &str, ctx: &serde_json::Value) -> anyhow::Result<Option<String>> {
    let t = load_templates();
    let mut hb = Handlebars::new();
    hb.set_strict_mode(true);
    hb.register_partial("header", t.header)?;
    match name {
        "report" => hb.register_template_string("report", t.report)?,
        "certificate" => hb.register_template_string("certificate", t.certificate)?,
        _ => anyhow::bail!("unknown template {name}"),
    };

    let tpl = match name {
        "report" => "report",
        "certificate" => "certificate",
        _ => unreachable!(),
    };
    match hb.render(tpl, ctx) {
        Ok(s) => Ok(Some(s)),
        Err(e) => {
            warn!("handlebars render failed for {name}: {e}");
            Ok(None)
        }
    }
}

/* ----------------------- HTML → PDF conversion -------------------------- */

/// Convert HTML to a PDF file using wkhtmltopdf/weasyprint; fallback to a tiny
/// `printpdf` doc if converters are missing.
fn html_to_pdf(html: &str, out_path: &Path) -> anyhow::Result<()> {
    // pick converter
    if let Some(bin) = env::var_os("ZT_WKHTMLTOPDF_PATH").map(PathBuf::from) {
        return run_wkhtmltopdf(&bin, html, out_path);
    }
    if let Ok(bin) = which::which("wkhtmltopdf") {
        return run_wkhtmltopdf(&bin, html, out_path);
    }
    if let Ok(bin) = which::which("weasyprint") {
        return run_weasyprint(&bin, html, out_path);
    }

    warn!("no HTML→PDF converter found; falling back to minimal PDF");
    write_minimal_html_fallback(html, out_path)
}

fn run_wkhtmltopdf(bin: &Path, html: &str, out_path: &Path) -> anyhow::Result<()> {
    let dir = out_path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    fs::write(tmp.path(), html.as_bytes())?;

    let status = Command::new(bin)
        .args([
            "--quiet", "--enable-local-file-access", "--page-size", "A4",
            tmp.path().to_string_lossy().as_ref(),
            out_path.to_string_lossy().as_ref(),
        ])
        .status()
        .with_context(|| "failed to spawn wkhtmltopdf")?;
    if !status.success() {
        anyhow::bail!("wkhtmltopdf exited with {:?}", status.code());
    }
    Ok(())
}

fn run_weasyprint(bin: &Path, html: &str, out_path: &Path) -> anyhow::Result<()> {
    let dir = out_path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    fs::write(tmp.path(), html.as_bytes())?;
    let status = Command::new(bin)
        .args([
            tmp.path().to_string_lossy().as_ref(),
            out_path.to_string_lossy().as_ref(),
        ])
        .status()
        .with_context(|| "failed to spawn weasyprint")?;
    if !status.success() {
        anyhow::bail!("weasyprint exited with {:?}", status.code());
    }
    Ok(())
}

/* ----------------------- Minimal PDF fallbacks --------------------------- */

fn write_minimal_html_fallback(html_excerpt: &str, out: &Path) -> anyhow::Result<()> {
    let (doc, page1, layer1) = PdfDocument::new("ZeroTrace Report", Mm(210.0), Mm(297.0), "Layer 1");
    let layer = doc.get_page(page1).get_layer(layer1);
    let font = doc.add_builtin_font(BuiltinFont::Helvetica)?;
    let font_bold = doc.add_builtin_font(BuiltinFont::HelveticaBold)?;
    layer.use_text("ZeroTrace Report (fallback)", 16.0, Mm(20.0), Mm(270.0), &font_bold);
    let mut y = 254.0;
    for line in wrap(&html_excerpt.replace('\n', " "), 90).into_iter().take(40) {
        layer.use_text(line, 8.5, Mm(20.0), Mm(y), &font);
        y -= 4.0;
        if y < 20.0 { break; }
    }
    if let Some(parent) = out.parent() { fs::create_dir_all(parent)?; }
    let f = fs::File::create(out)?;
    let mut buf = BufWriter::new(f);
    doc.save(&mut buf)?;   // <-- BufWriter
    Ok(())
}

fn write_minimal_cert_pdf(att: &Attestation, pubkey_hex: &str, sig_hex: &str, out: &Path) -> anyhow::Result<()> {
    let (doc, page1, layer1) = PdfDocument::new("ZeroTrace Certificate", Mm(210.0), Mm(297.0), "Layer 1");
    let layer = doc.get_page(page1).get_layer(layer1);
    let font = doc.add_builtin_font(BuiltinFont::Helvetica)?;
    let font_bold = doc.add_builtin_font(BuiltinFont::HelveticaBold)?;
    layer.use_text("ZeroTrace Erasure Certificate (fallback)", 16.0, Mm(20.0), Mm(270.0), &font_bold);

    let lines = vec![
        format!("Job ID: {}", att.job_id),
        format!("Run ID: {}", att.run_id),
        format!("Created: {}", att.created_utc),
        format!("Algorithm: {}", att.algorithm),
        format!("Plan Fingerprint (BLAKE3): {}", att.plan_fingerprint_b3),
        format!("Audit Rows: {}", att.audit.row_count),
        format!("Audit Digest: {}", att.audit.digest_b3),
        format!("Public Key: {}", pubkey_hex),
        format!("Signature: {}", sig_hex),
    ];
    let mut y = 252.0;
    for l in lines {
        layer.use_text(l, 10.0, Mm(20.0), Mm(y), &font);
        y -= 6.0;
    }
    if let Some(parent) = out.parent() { fs::create_dir_all(parent)?; }
    let f = fs::File::create(out)?;
    let mut buf = BufWriter::new(f);
    doc.save(&mut buf)?;   // <-- BufWriter
    Ok(())
}

/* ----------------------- Data shapers & utilities ------------------------ */

fn build_job_context(pool: &db::DbPool, job_id: &str) -> anyhow::Result<serde_json::Value> {
    let (job_name, status, run_count, first_ts, last_ts, total_logs) = load_job_stats(pool, job_id)?;
    let pass_mix = {
        // Try to read plan to shape pass mix
        let passes = crate::state::db::with_conn(pool, |c| {
            let mut s = c.prepare("SELECT params_json FROM jobs WHERE id=?1")?;
            let js: String = s.query_row(rusqlite::params![job_id], |r| r.get(0))?;
            let plan: crate::ipc::types::ErasePlan = serde_json::from_str(&js)?;
            Ok::<_, anyhow::Error>(plan.passes)
        }).unwrap_or_default();
        let series = crate::reports::visuals::shape_pass_mix(&passes);
        json!(series)
    };

    Ok(json!({
        "job": {
            "id": job_id,
            "name": job_name,
            "status": status,
            "run_count": run_count,
            "first_log": first_ts,
            "last_log": last_ts,
            "total_log_rows": total_logs,
            "generated_utc": now_utc_rfc3339(),
        },
        "charts": {
            "pass_mix": pass_mix
        }
    }))
}

fn load_job_stats(pool: &db::DbPool, job_id: &str) -> anyhow::Result<(String,String,u32,Option<String>,Option<String>,usize)> {
    let job_row = db::with_conn(pool, |c| {
        let mut s = c.prepare("SELECT name, status, run_count FROM jobs WHERE id=?1")?;
        let r = s.query_row([job_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)? as u32))
        })?;
        Ok::<_, anyhow::Error>(r)
    })?;

    let (first_ts, last_ts, total_logs) = db::with_conn(pool, |c| {
        let mut s = c.prepare("SELECT MIN(ts_utc), MAX(ts_utc), COUNT(*) FROM audit_logs WHERE job_id=?1")?;
        let r = s.query_row([job_id], |r| {
            Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?))
        })?;
        Ok::<_, anyhow::Error>((r.0, r.1, r.2 as usize))
    })?;

    Ok((job_row.0, job_row.1, job_row.2, first_ts, last_ts, total_logs))
}

fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for w in s.split_whitespace() {
        if line.len() + w.len() + 1 > width {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() { line.push(' '); }
        line.push_str(w);
    }
    if !line.is_empty() { out.push(line); }
    out
}

/* ----------------------- Signing helper ---------------------------------- */

fn sign_ed25519(payload: &[u8], key_path: Option<&Path>) -> anyhow::Result<(String, String, Option<String>)> {
    use ed25519_dalek::{Signer, VerifyingKey};
    // load or generate
    let (sk, origin) = if let Some(p) = key_path {
        let hex = fs::read_to_string(p).with_context(|| format!("read key from {}", p.display()))?;
        (parse_hex_secret(&hex)?, "file")
    } else if let Ok(envp) = env::var("ZT_CERT_KEY_PATH") {
        let hex = fs::read_to_string(&envp).with_context(|| format!("read key from {}", envp))?;
        (parse_hex_secret(&hex)?, "env")
    } else {
        warn!("no key provided; generating ephemeral Ed25519 keypair");
        let mut rng = rand::rngs::OsRng;
        (ed25519_dalek::SigningKey::generate(&mut rng), "gen")
    };

    let vk: VerifyingKey = sk.verifying_key();
    let sig = sk.sign(payload);
    let sig_hex = hex_lower(&sig.to_bytes());
    let pk_hex = hex_lower(&vk.to_bytes());

    let pem_chain = if origin == "gen" {
        Some(format!(
            "-----BEGIN ZEROTRACE-ED25519 PUBLIC KEY-----\n{}\n-----END ZEROTRACE-ED25519 PUBLIC KEY-----",
            STANDARD.encode(vk.to_bytes())   // was base64::encode(...)
        ))
    } else { None };

    Ok((pk_hex, sig_hex, pem_chain))
}

fn parse_hex_secret(s: &str) -> anyhow::Result<ed25519_dalek::SigningKey> {
    let trimmed = s.trim();
    let bytes = hex::decode(trimmed)?;
    if bytes.len() != 32 {
        anyhow::bail!("expected 32-byte Ed25519 secret (hex)");
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&bytes);
    Ok(ed25519_dalek::SigningKey::from_bytes(&arr))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{:02x}", b));
    }
    out
}
