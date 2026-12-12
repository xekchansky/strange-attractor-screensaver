//! Launch seeds shared by every shell.

use std::time::{SystemTime, UNIX_EPOCH};

/// A seed that differs between launches, so every start picks a new attractor.
pub fn time_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15)
        ^ u64::from(std::process::id())
}

/// The seed of one display in a multi-monitor session.
///
/// Mixing the display index keeps every monitor on a different attractor
/// while one launch stays a single seed.
pub fn seed_for(seed: u64, index: usize) -> u64 {
    seed ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_display_gets_a_different_seed() {
        let seed = 42;
        let seeds: Vec<u64> = (0..4).map(|index| seed_for(seed, index)).collect();
        assert_eq!(seeds[0], seed);
        for (index, first) in seeds.iter().enumerate() {
            for second in seeds.iter().skip(index + 1) {
                assert_ne!(first, second);
            }
        }
    }

    #[test]
    fn a_display_seed_is_stable() {
        assert_eq!(seed_for(42, 2), seed_for(42, 2));
        assert_eq!(seed_for(42, 1), 42 ^ 0x9E37_79B9_7F4A_7C15);
    }
}
