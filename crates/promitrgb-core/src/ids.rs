//! GUID-like identifiers for presets and profiles, so links between them survive
//! renames. An id is 128 bits, hashed from what it names, the time, a counter and
//! per-process random keys, written as `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// A new id for something described by `context` (say, a device and a preset name).
/// Different every call.
pub fn new_id(context: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    // Each RandomState has its own random keys.
    let half = |salt: u8| {
        let mut h = RandomState::new().build_hasher();
        h.write_u8(salt);
        h.write(context.as_bytes());
        h.write_u128(now);
        h.write_u64(n);
        h.write_u32(std::process::id());
        h.finish()
    };
    let (a, b) = (half(0), half(1));
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xffff,
        b >> 48,
        b & 0xffff_ffff_ffff
    )
}

#[cfg(test)]
mod tests {
    use super::new_id;

    #[test]
    fn ids_look_like_guids_and_differ() {
        let a = new_id("x");
        let b = new_id("x");
        assert_ne!(a, b);
        let parts: Vec<usize> = a.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12]);
        assert!(a.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
    }
}
