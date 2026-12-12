//! How the rendered trail is colored.

use serde::{Deserialize, Serialize};

/// Selects how the rendered trail is colored.
///
/// The mode is sampled randomly at startup (deterministically for a given
/// seed) and can be overridden by the demo's `--color-mode` flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TraceColorMode {
    /// Rainbow gradient along the trace (position of the point in the trail).
    Trail,
    /// Grayscale fade from black (oldest) to white (newest), so the tail
    /// blends into the black background.
    Age,
    /// Color by the point's distance from the camera.
    Depth,
    /// Color by the point's coordinates: x→red, y→green, z→blue.
    Spatial,
}

impl TraceColorMode {
    /// Every mode, in declaration order.
    pub const ALL: [Self; 4] = [Self::Trail, Self::Age, Self::Depth, Self::Spatial];

    /// The stable lowercase name used in the JSON catalog and CLI flags.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trail => "trail",
            Self::Age => "age",
            Self::Depth => "depth",
            Self::Spatial => "spatial",
        }
    }

    /// Parse a mode from its stable lowercase name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.as_str() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_round_trips_and_unknown_names_are_rejected() {
        for mode in TraceColorMode::ALL {
            assert_eq!(TraceColorMode::from_name(mode.as_str()), Some(mode));
        }
        assert_eq!(TraceColorMode::from_name("rainbow"), None);
        assert_eq!(TraceColorMode::from_name("Trail"), None);
    }
}
