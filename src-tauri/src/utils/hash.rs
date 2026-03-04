//! Hash utilities: per-pass hashing, chunked file hashing, Merkle roots, and JSON-ready manifests.
//!
//! - Fast defaults (`BLAKE3`) + standard (`SHA-256`).
//! - Streamed I/O for large files.
//! - Optional per-pass salt (deterministic, independent, traceable).
//! - Deterministic Merkle root over chunk digests for verification and receipts.

#![forbid(unsafe_code)]

use chrono::{DateTime, Utc};
use log::{debug, trace, warn};
use serde::{Deserialize, Serialize};
use sha2::{Digest as ShaDigest, Sha256};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;
use chrono::TimeZone;

/// Chunk size hard floor to avoid pathological tiny reads.
const MIN_CHUNK_SIZE: usize = 4 * 1024; // 4 KiB

/// Emit a progress log roughly every this many bytes hashed (per file).
const LOG_EVERY_BYTES: u64 = 64 * 1024 * 1024; // 64 MiB

/// Hash algorithm selector.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
pub enum Algo {
    /// BLAKE3 (fast, 256-bit output).
    Blake3,
    /// SHA-256 (ubiquitous, 256-bit output).
    Sha256,
}

/// 32-byte digest (works for BLAKE3 and SHA-256).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct Digest32(#[serde(with = "serde_hex_32")] pub [u8; 32]);

impl Digest32 {
    /// Hex (lowercase) for logs, JSON, and receipts.
    #[inline]
    pub fn to_hex(self) -> String {
        let mut s = String::with_capacity(64);
        for b in &self.0 {
            let _ = write!(s, "{:02x}", b);
        }
        s
    }
}

/// Compute a digest for in-memory data.
pub fn hash_bytes(algo: Algo, data: &[u8]) -> Digest32 {
    match algo {
        Algo::Blake3 => Digest32(*blake3::hash(data).as_bytes()),
        Algo::Sha256 => {
            let mut h = Sha256::new();
            h.update(data);
            let out = h.finalize();
            let mut bytes = [0u8; 32];
            bytes.copy_from_slice(&out);
            Digest32(bytes)
        }
    }
}

/// Compute a digest for a readable stream.
pub fn hash_reader<R: Read>(algo: Algo, mut rdr: R, buf_size: usize) -> io::Result<Digest32> {
    let mut buf = vec![0u8; buf_size.max(MIN_CHUNK_SIZE)];
    match algo {
        Algo::Blake3 => {
            let mut hasher = blake3::Hasher::new();
            loop {
                let n = rdr.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(Digest32(*hasher.finalize().as_bytes()))
        }
        Algo::Sha256 => {
            let mut hasher = Sha256::new();
            loop {
                let n = rdr.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            let out = hasher.finalize();
            let mut bytes = [0u8; 32];
            bytes.copy_from_slice(&out);
            Ok(Digest32(bytes))
        }
    }
}

/// Chunk digest (both algorithms) for a segment of a file.
/// Stored as hex to be JSON-friendly and human-inspectable.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChunkHash {
    /// Chunk ordinal starting at 0.
    pub index: u64,
    /// Absolute file offset in bytes.
    pub offset: u64,
    /// Bytes actually read in this chunk (last chunk may be short).
    pub len: u64,
    /// BLAKE3 digest (hex).
    pub blake3: String,
    /// SHA-256 digest (hex).
    pub sha256: String,
}

/// File entry inside a manifest.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManifestEntry {
    /// File path (lossy UTF-8).
    pub path: String,
    /// File size in bytes.
    pub size: u64,
    /// Last modified (UTC, RFC3339).
    pub modified_utc: String,
    /// Per-chunk digests.
    pub chunks: Vec<ChunkHash>,
    /// Merkle root of BLAKE3 chunk digests (hex), if any.
    pub merkle_blake3: Option<String>,
    /// Merkle root of SHA-256 chunk digests (hex), if any.
    pub merkle_sha256: Option<String>,
}

/// Manifest for a batch (directory, set selection, or entire device snapshot).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    /// Schema version (bump on breaking changes).
    pub version: u32,
    /// Created at (UTC).
    pub created_utc: String,
    /// Entries.
    pub files: Vec<ManifestEntry>,
    /// Aggregate stats.
    pub total_bytes: u64,
    /// Count of files included.
    pub total_files: usize,
}

/// Hash a file by chunks, returning all per-chunk digests (both algos).
///
/// Logging:
/// - `debug!` on start/finish (size, time).
/// - `trace!` per chunk (index, len).
pub fn hash_file_chunks(
    path: &Path,
    chunk_size: usize,
) -> io::Result<(Vec<Digest32>, Vec<Digest32>, Vec<ChunkHash>)> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::new(io::ErrorKind::Other, "not a regular file"));
    }

    let size = meta.len();
    debug!(
        "hash_file_chunks: start path={} size={} chunk_size={}",
        path.display(),
        size,
        chunk_size
    );

    let mut rdr = BufReader::with_capacity(chunk_size.max(MIN_CHUNK_SIZE), file);
    let mut buf = vec![0u8; chunk_size.max(MIN_CHUNK_SIZE)];
    let mut off: u64 = 0;
    let mut idx: u64 = 0;
    let mut next_log = LOG_EVERY_BYTES;

    let mut blake_chunks: Vec<Digest32> = Vec::new();
    let mut sha_chunks: Vec<Digest32> = Vec::new();
    let mut rows: Vec<ChunkHash> = Vec::new();

    loop {
        let n = rdr.read(&mut buf)?;
        if n == 0 {
            break;
        }

        let slice = &buf[..n];
        let d_b3 = blake3::hash(slice);
        let mut h_sha = Sha256::new();
        h_sha.update(slice);
        let sha = h_sha.finalize();

        let mut sha_arr = [0u8; 32];
        sha_arr.copy_from_slice(&sha);
        let b3_arr = *d_b3.as_bytes();

        blake_chunks.push(Digest32(b3_arr));
        sha_chunks.push(Digest32(sha_arr));

        let row = ChunkHash {
            index: idx,
            offset: off,
            len: n as u64,
            blake3: hex_lower(&b3_arr),
            sha256: hex_lower(&sha_arr),
        };
        trace!(
            "hash_file_chunks: chunk index={} off={} len={}",
            idx,
            off,
            n
        );
        rows.push(row);

        off += n as u64;
        idx += 1;

        if off >= next_log {
            debug!("hash_file_chunks: progress path={} hashed={}B", path.display(), off);
            next_log += LOG_EVERY_BYTES;
        }
    }

    debug!(
        "hash_file_chunks: done path={} chunks={} total={}B",
        path.display(),
        rows.len(),
        off
    );
    Ok((blake_chunks, sha_chunks, rows))
}

/// Build a `ManifestEntry` for a single file (skips symlinks, dirs).
///
/// Computes Merkle roots over chunk digests for both algorithms.
/// Returns `Ok(None)` when the path is not a regular file or is a symlink.
pub fn manifest_entry_for_file(path: &Path, chunk_size: usize) -> io::Result<Option<ManifestEntry>> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        warn!("manifest_entry_for_file: skipping symlink {}", path.display());
        return Ok(None);
    }
    if !meta.is_file() {
        return Ok(None);
    }

    let size = meta.len();
    let modified: DateTime<Utc> = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| Utc.timestamp_opt(d.as_secs() as i64, d.subsec_nanos()).single())
        .flatten()
        .unwrap_or_else(Utc::now);

    let (b3, sh, rows) = hash_file_chunks(path, chunk_size)?;
    let merkle_b3 = merkle_root(&b3, Algo::Blake3).map(Digest32::to_hex);
    let merkle_sha = merkle_root(&sh, Algo::Sha256).map(Digest32::to_hex);

    Ok(Some(ManifestEntry {
        path: path.to_string_lossy().to_string(),
        size,
        modified_utc: modified.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        chunks: rows,
        merkle_blake3: merkle_b3,
        merkle_sha256: merkle_sha,
    }))
}

/// Build a manifest from an iterator of paths.
///
/// Paths that are directories are ignored here (callers should expand
/// directories beforehand if desired).
pub fn build_manifest<I, P>(paths: I, chunk_size: usize) -> io::Result<Manifest>
where
    I: IntoIterator<Item = P>,
    P: AsRef<Path>,
{
    let mut files = Vec::new();
    let mut total: u64 = 0;

    for p in paths {
        let p = p.as_ref();
        match manifest_entry_for_file(p, chunk_size) {
            Ok(Some(entry)) => {
                total += entry.size;
                files.push(entry);
            }
            Ok(None) => { /* skipped: symlink/dir */ }
            Err(e) => {
                warn!("build_manifest: failed {}: {}", p.display(), e);
            }
        }
    }

    let manifest = Manifest {
        version: 1,
        created_utc: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        total_bytes: total,
        total_files: files.len(),
        files,
    };
    Ok(manifest)
}

/// Compute a Merkle root of leaf digests using the chosen algorithm.
/// Concatenate children bytes and hash that as the parent node.
/// If no leaves, returns `None`. If one leaf, that leaf is the root.
pub fn merkle_root(leaves: &[Digest32], algo: Algo) -> Option<Digest32> {
    if leaves.is_empty() {
        return None;
    }
    let mut level: Vec<Digest32> = leaves.to_vec();
    while level.len() > 1 {
        let mut next = Vec::with_capacity((level.len() + 1) / 2);
        let mut i = 0usize;
        while i < level.len() {
            let left = level[i].0;
            let right = if i + 1 < level.len() {
                level[i + 1].0
            } else {
                // If odd, promote last (common variant).
                level[i].0
            };
            let mut concat = [0u8; 64];
            concat[..32].copy_from_slice(&left);
            concat[32..].copy_from_slice(&right);
            next.push(hash_bytes(algo, &concat));
            i += 2;
        }
        level = next;
    }
    level.first().copied()
}

/// Derive a deterministic per-pass BLAKE3 key from a pass index.
/// Use to produce pass-scoped digests that remain independent.
pub fn blake3_key_for_pass(pass_index: u32) -> [u8; 32] {
    // Domain separation string is project-scoped to avoid collisions.
    const CONTEXT: &str = "zerotrace.pass.v1";
    let seed = pass_index.to_le_bytes(); // [u8; 4]
    blake3::derive_key(CONTEXT, &seed)   // -> [u8; 32]
}

/// Compute a BLAKE3 keyed digest for a chunk under a given pass index.
pub fn blake3_keyed_for_pass(pass_index: u32, data: &[u8]) -> Digest32 {
    let key: [u8; 32] = blake3_key_for_pass(pass_index);
    let out = blake3::keyed_hash(&key, data);
    Digest32(*out.as_bytes())
}


/// Helper: lowercase hex for a 32-byte array.
#[inline]
fn hex_lower(bytes: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in bytes {
        let _ = write!(s, "{:02x}", b);
    }
    s
}

/// Serde helper to (de)serialize a fixed 32-byte array as hex.
mod serde_hex_32 {
    use serde::{de::Error, Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(bytes: &[u8; 32], s: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut out = String::with_capacity(64);
        for b in bytes {
            out.push_str(&format!("{:02x}", b));
        }
        s.serialize_str(&out)
    }

    pub fn deserialize<'de, D>(d: D) -> Result<[u8; 32], D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(d)?;
        if s.len() != 64 {
            return Err(D::Error::custom("expected 64 hex chars"));
        }
        let mut out = [0u8; 32];
        for i in 0..32 {
            let byte = u8::from_str_radix(&s[2 * i..2 * i + 2], 16)
                .map_err(|_| D::Error::custom("invalid hex"))?;
            out[i] = byte;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hash_bytes_consistency() {
        let msg = b"hello world";
        let b3 = hash_bytes(Algo::Blake3, msg);
        let b3_again = hash_bytes(Algo::Blake3, msg);
        assert_eq!(b3.0, b3_again.0);

        let s1 = hash_bytes(Algo::Sha256, msg);
        let s2 = hash_bytes(Algo::Sha256, msg);
        assert_eq!(s1.0, s2.0);
    }

    #[test]
    fn test_merkle_single_leaf() {
        let d = hash_bytes(Algo::Blake3, b"x");
        let root = merkle_root(&[d], Algo::Blake3).unwrap();
        assert_eq!(root.0, d.0);
    }
}
