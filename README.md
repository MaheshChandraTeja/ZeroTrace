<h1 align="center">ZeroTrace</h1>

<p align="center">
  <b>Secure, verifiable data destruction for modern systems.</b><br/>
  Local-first. Automation-friendly. Built for operators who need auditability.
</p>

<p align="center">
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-blue">
  <img alt="Language" src="https://img.shields.io/badge/language-C%2B%2B-00599C">
  <img alt="Security" src="https://img.shields.io/badge/security-local--only-green">
  <img alt="Focus" src="https://img.shields.io/badge/focus-secure%20data%20erasure-red">
</p>

<p align="center">
  <a href="#quick-start">Quick Start</a> •
  <a href="#features">Features</a> •
  <a href="#security-model">Security Model</a> •
  <a href="#receipts-and-audit">Receipts</a> •
  <a href="#cli">CLI</a> •
  <a href="#roadmap">Roadmap</a>
</p>

---

## What it does (and why you should care)

Deleting a file usually means “remove the pointer.” The data often remains recoverable with forensic tooling.

**ZeroTrace** is a secure deletion engine that aims to leave **no recoverable trace** by combining controlled overwrites, metadata cleanup, and optional system-wide sanitization (free space, snapshots where applicable), with **verifiable receipts** for audit and compliance use.

**Design goals**
- Deterministic destruction workflows
- Evidence you can audit: receipts, hashes, optional signatures
- Local-first operation (no cloud dependency)
- CLI-first ergonomics for automation, plus operator-friendly output
- Guardrails to reduce “oops I nuked the wrong folder” incidents

---

## Quick Start

> Replace the commands below with your actual binary name / build instructions if different.

### 1) Build

```bash
# Example (adjust to your build system)
mkdir -p build && cd build
cmake ..
cmake --build . --config Release
```

### 2) Verify it runs

```bash
zerotrace --help
```

### 3) Dry run first (seriously)

```bash
zerotrace shred "/path/to/sensitive" --recursive --dry-run
```

---

## Features

### Secure File & Directory Shredding
- Multi-pass overwrite profiles
- Recursive directory shredding
- Filename and metadata noise (where supported)
- NTFS Alternate Data Stream cleanup (Windows)
- Optional post-overwrite deletion
- Optional verification pass

### Free Space Sanitization
- Controlled overwrite of free space to eliminate residual fragments
- Filesystem-aware behavior (where supported)
- Optional SSD/TRIM integration (storage-dependent)
- Automatic wipe-artifact cleanup

### Snapshot / Shadow Copy Handling (Platform-dependent)
- Detect snapshots where applicable
- Optional purge workflows (requires appropriate privilege)
- Dry-run planning to avoid accidental destruction

### Receipts & Audit Evidence
- Canonical receipts (JSON)
- SHA-256 integrity binding
- Optional certificate-based signature support
- Exportable audit report formats (HTML/PDF if available)

---

## Built-in Erasure Algorithms

Choose the profile that matches your security/performance needs.

| Profile | Description | Typical Use |
|---|---|---|
| Zero Fill | 1 pass overwrite | Speed-first sanitization |
| NIST 800-88 | modern “clear” guidance (implementation-dependent) | Compliance-friendly default |
| DoD 5220.22-M | legacy multi-pass | Higher assurance, slower |
| Schneier 7-Pass | multi-pass strategy | High assurance, slowest |

> Note: Effectiveness depends on storage medium, filesystem behavior, caching, wear-leveling (SSDs), and OS constraints.

---

## Architecture

```text
ZeroTrace
 ├─ Core Engine
 │   ├─ Secure Overwrite
 │   ├─ Filesystem / Metadata Cleanup
 │   ├─ Free Space Sanitization
 │   └─ Verification
 │
 ├─ CLI Interface
 │
 └─ Receipts / Audit Pipeline
     ├─ Canonical JSON
     ├─ Hash binding (SHA-256)
     ├─ Optional signatures
     └─ Export (HTML/PDF if enabled)
```

---

## CLI

### Examples

#### Shred a directory (recursive)
```bash
zerotrace shred "/sensitive-data" --recursive
```

#### Dry-run preview (safe planning)
```bash
zerotrace shred "/sensitive-data" --recursive --dry-run
```

#### Shred a single file
```bash
zerotrace shred "/records/report.pdf"
```

#### Wipe free space
```bash
zerotrace freespace "/"
```

#### Generate a receipt
```bash
zerotrace shred "/records" --receipt
```

---

## Receipts and Audit

Receipts are intended to answer:
- What was targeted?
- What policy/profile was used?
- What was actually performed?
- When did it happen?
- Can the output be independently verified later?

**Suggested receipt structure (example fields)**
- job id, timestamp, operator context (optional)
- target list (paths, sizes, volume identifiers)
- erase profile and passes
- per-item status
- receipt hash (SHA-256)
- optional signature + certificate chain

---

## Security Model

### Guardrails
- **Dry-run** support to validate targets and actions
- Explicit flags for destructive operations
- Path validation (recommended: absolute paths)
- Structured logs + receipts for post-op traceability

### Threat Model (practical)
ZeroTrace is built to reduce recoverable traces under typical forensic recovery attempts. It cannot “override physics”:
- SSD wear-leveling and controller behavior can limit overwrite guarantees
- Filesystems may keep copies, journals, or metadata remnants
- OS caching, snapshot systems, and backups can preserve older versions

When you need the highest assurance, pair secure erase with:
- full-disk encryption + key destruction
- verified secure-erase commands supported by the drive
- controlled policy around snapshots/backups

---

## Comparison (because everyone secretly wants this)

| Tool | Multi-pass overwrite | Free-space wipe | Receipts / verification | Snapshot handling | Local-first |
|---|---:|---:|---:|---:|---:|
| **ZeroTrace** | ✅ | ✅ | ✅ | ✅ (platform-dependent) | ✅ |
| `rm` / Explorer delete | ❌ | ❌ | ❌ | ❌ | ✅ |
| `shred` (Linux) | ✅ | ⚠️ (separate steps) | ❌ | ❌ | ✅ |
| `sdelete` (Windows) | ✅ | ✅ | ❌ | ❌ | ✅ |
| BleachBit | ⚠️ | ✅ | ❌ | ❌ | ✅ |

> This table is a “feature posture” comparison, not a security guarantee.

---

## Contributing

Contributions are welcome:
- bug reports with reproduction steps
- test cases (especially edge cases)
- performance benchmarks
- receipt spec improvements

Suggested workflow:
1. Fork
2. Create a feature branch
3. Add tests where possible
4. Open a PR with a clear description

---

## 🏢 About

**Built by**  
**Mahesh Chandra Teja Garnepudi**  
**Sagarika Srivastava**

**Organization**  
**Kairais Tech**  
https://www.kairais.com

---

## 📄 License

ZeroTrace is proprietary software.  
Third‑party dependencies are licensed under their respective terms and used in compliance.

---
