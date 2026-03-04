# ZeroTrace

**Deterministic, verifiable, and compliance-grade data erasure.**

ZeroTrace is a cross-platform secure erasure system designed to permanently destroy data at the file, volume, and device level—while producing auditable, standards-aligned proof of destruction. It combines a low-level Rust erasure engine with a modern, local-first desktop UI.

Built for engineers, security teams, and compliance-driven environments where *“delete” is not enough*.

---

## Why ZeroTrace

Data erasure tools usually fall into one of two camps:
- simple UI tools that hide what they’re doing, or  
- low-level utilities that are powerful but unsafe and opaque.

ZeroTrace is intentionally built in between.

It exposes **exactly what is being erased, how it is erased, and how the result is verified**, without sacrificing usability or safety.

Key principles:
- **Determinism** – erasure plans are reproducible and snapshot-based  
- **Verification** – erasure is measured, not assumed  
- **Observability** – every operation is logged and auditable  
- **Safety** – guardrails against accidental or irreversible mistakes  

---

## Research Motivation

Modern storage systems are increasingly opaque, heterogeneous, and stateful—yet data destruction is still treated as a best-effort operation with limited guarantees. This project explores **what it means for data erasure to be verifiable, reproducible, and formally reasoned about**, rather than implicitly trusted.

ZeroTrace is motivated by questions at the intersection of **systems engineering, storage reliability, security, and human-centered tooling**:
- How can destructive operations be made deterministic and replayable?
- What verification models meaningfully attest to physical and logical data removal?
- How should erasure adapt to hardware behavior, thermals, and power constraints without compromising guarantees?
- What does “auditability” mean for low-level system actions executed outside managed environments?

By treating erasure as an observable, snapshot-driven system with explicit verification semantics, ZeroTrace serves both as a practical tool and as a platform for studying trustworthy system behavior under irreversible operations.

---

## Features

### Core Erasure
- Disk erase and file shredder (dual-mode engine)
- Secure free-space wiping
- Cross-drive sanitization
- Bad-sector detection and handling
- Parallel erasure with controlled IO scheduling

### Verification & Proof
- Sample-based and full verification passes
- Deterministic erase snapshots
- Cryptographic hashing per pass
- Visual verification matrices
- Signed PDF erasure certificates

### Algorithms Supported
- DoD 5220.22-M
- Gutmann (35-pass)
- NIST 800-88
- ATA Secure Erase
- Crypto Erase
- Vendor-specific secure tools (where supported)

### Intelligence & Safety
- Thermal-aware and power-aware throttling
- Adaptive erasure profiles (SSD vs HDD, laptop vs workstation)
- Accidental delete protection (safe-lists, hold-to-confirm)
- Background execution and job persistence

### Operations & Compliance
- Structured audit logs with rotation
- SQLite-backed job history
- Compliance mappings (NIST, GDPR, PCI-DSS, HIPAA references)
- Report export (CSV, JSON, PDF)
- Scheduled erasure jobs

---

## Architecture Overview

ZeroTrace is a **local-first desktop application** built with a strict separation between UI, orchestration, and erasure logic.


┌──────────────┐
│   Vue 3 UI   │
│  (Pinia)     │
└──────┬───────┘
       │ Typed IPC
┌──────▼───────┐
│   Tauri      │
└──────┬───────┘
       │
┌──────▼───────┐
│ Rust Engine  │
│  (Tokio)     │
└──────┬───────┘
       │
┌──────▼───────┐
│ OS / Hardware│
└──────────────┘

---

## Erasure Workflow

1. **Scan** – Detect devices, paths, capacity, and risk signals  
2. **Plan** – Select algorithm, passes, verification mode, profiles, and compliance targets  
3. **Execute** – Parallel erasure with live progress and adaptive throttling  
4. **Verify** – Perform verification passes and generate visual matrices  
5. **Certify** – Issue signed erasure certificates and export reports  

---

## Security Model

- Local-only execution (no cloud dependency)
- Strict Tauri capability allowlisting
- No silent destructive actions
- Explicit confirmation for irreversible operations
- Append-only audit logs and timestamped certificates

---

## Tech Stack

- **Frontend**: Vue 3, TypeScript, Pinia, Bulma, Vite  
- **Desktop Runtime**: Tauri  
- **Backend**: Rust, Tokio  
- **Storage**: SQLite  
- **Platforms**: Windows, Linux, macOS  

---

## Development Status

ZeroTrace is under active development as a milestone-driven system focused on correctness, observability, and extensibility. The architecture is designed to support formal review, experimentation, and future research extensions.

---

## Authors

**Mahesh Chandra Teja Garnepudi**  
**Sagarika Srivastava**  

Built at **Kairais Tech**

---

## License

This project is currently private and research-grade.  
Licensing details will be published at a later stage.

---