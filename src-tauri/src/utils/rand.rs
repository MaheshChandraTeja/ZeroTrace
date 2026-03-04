//! Secure randomness helpers suitable for wipe patterns, nonces, and salts.
//!
//! - Thread-local CSPRNG (`ChaCha20Rng`) seeded from OS entropy.
//! - Simple APIs: `fill`, `bytes`, `gen_range`, `hex`.
//! - No `unsafe`. Buffers you pass in remain yours; overwrite as needed.

#![forbid(unsafe_code)]

use log::{debug, trace, warn};
use rand::{Rng, RngCore, SeedableRng};
use rand::distributions::{Alphanumeric, DistString, Standard, Distribution};
use rand::rngs::OsRng;
use rand_chacha::ChaCha20Rng;
use std::cell::RefCell;
use zeroize::Zeroize;

/// Re-seed after roughly this many bytes generated to reduce long-lived state exposure.
const RESEED_THRESHOLD_BYTES: u64 = 32 * 1024 * 1024; // 32 MiB

thread_local! {
    /// Thread-local CSPRNG + bytes-emitted counter.
    static TLS_RNG: RefCell<(ChaCha20Rng, u64)> = RefCell::new((seeded_from_os(), 0));
}

/// Seed a `ChaCha20Rng` from the OS CSPRNG.
fn seeded_from_os() -> ChaCha20Rng {
    let mut seed = [0u8; 32];
    OsRng.fill_bytes(&mut seed);
    let rng = ChaCha20Rng::from_seed(seed);
    seed.zeroize();
    rng
}

/// Fill a buffer with cryptographically secure random bytes.
///
/// Logs a one-line `debug!` per call and `trace!` when re-seeding occurs.
pub fn fill(buf: &mut [u8]) {
    TLS_RNG.with(|cell| {
        let (rng, count) = &mut *cell.borrow_mut();
        rng.fill_bytes(buf);
        *count += buf.len() as u64;
        debug!("rand::fill: {} bytes", buf.len());
        if *count >= RESEED_THRESHOLD_BYTES {
            trace!("rand::fill: reseed threshold hit -> reseeding");
            *rng = seeded_from_os();
            *count = 0;
        }
    });
}

/// Allocate a vector of random bytes of length `n`.
#[inline]
pub fn bytes(n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    fill(&mut v);
    v
}

/// Generate a random value using `Standard` distribution.
#[inline]
pub fn gen<T>() -> T
where
    Standard: Distribution<T>,
{
    TLS_RNG.with(|cell| {
        let (rng, count) = &mut *cell.borrow_mut();
        let v: T = rng.gen();
        *count += std::mem::size_of::<T>() as u64;
        v
    })
}

/// Generate uniformly in `[low, high)` for numeric types.
#[inline]
pub fn gen_range<T>(low: T, high: T) -> T
where
    T: rand::distributions::uniform::SampleUniform + PartialOrd + Copy,
{
    if !(low < high) {
        warn!("rand::gen_range: low >= high; returning low");
        return low;
    }
    TLS_RNG.with(|cell| {
        let (rng, count) = &mut *cell.borrow_mut();
        let v: T = rng.gen_range(low..high);
        *count += std::mem::size_of::<T>() as u64;
        v
    })
}

/// 96-bit nonce (12 bytes) — good size for AEAD algorithms (e.g., AES-GCM).
#[inline]
pub fn nonce_96() -> [u8; 12] {
    let mut n = [0u8; 12];
    fill(&mut n);
    n
}

/// Lowercase hex string of length `2*len`, filled with secure randomness.
pub fn hex(len: usize) -> String {
    let b = bytes(len);
    let mut s = String::with_capacity(len * 2);
    for v in b {
        let _ = std::fmt::Write::write_fmt(&mut s, format_args!("{:02x}", v));
    }
    s
}

/// Random ASCII string (url/file-name friendly).
#[inline]
pub fn ascii(len: usize) -> String {
    TLS_RNG.with(|cell| {
        let (rng, count) = &mut *cell.borrow_mut();
        let s = Alphanumeric.sample_string(rng, len);
        *count += len as u64;
        s
    })
}

/// Overwrite a buffer with random data (useful for one of the wipe passes).
///
/// If you plan to reuse the buffer later, consider zeroizing after usage.
pub fn overwrite_with_random(buf: &mut [u8]) {
    fill(buf);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hex_len() {
        let s = hex(32);
        assert_eq!(s.len(), 64);
    }

    #[test]
    fn test_nonce_unique() {
        let a = nonce_96();
        let b = nonce_96();
        assert_ne!(a, b);
    }
}
