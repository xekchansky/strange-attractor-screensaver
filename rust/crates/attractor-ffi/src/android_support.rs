//! Platform-neutral pieces of the Android JNI bridge.
//!
//! The JNI entry points themselves only exist on Android, where they need the
//! NDK's window functions and the `jni` crate. Everything that can be decided
//! without a device lives here, so the normal workspace test run on a desktop
//! covers the settings rule, the frame interval and the catalog the picker
//! lists.

use std::error::Error;
use std::fmt;

use attractor_core::TraceColorMode;
use attractor_shell::seed::time_seed;
use attractor_shell::{Settings, selection};

use crate::catalog_export::{self, CatalogExportError};

pub use crate::catalog_export::CatalogChoice;

/// A failure while preparing the arguments for the Android bridge.
#[derive(Debug)]
pub enum BridgeError {
    /// The bundled catalog cannot be read.
    Catalog(selection::SelectionError),
    /// The catalog cannot be written as JSON.
    Encode(serde_json::Error),
}

impl fmt::Display for BridgeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Catalog(error) => write!(formatter, "{error}"),
            Self::Encode(error) => write!(formatter, "cannot encode the catalog: {error}"),
        }
    }
}

impl Error for BridgeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Catalog(error) => Some(error),
            Self::Encode(error) => Some(error),
        }
    }
}

/// The catalog the settings activity lists, as a JSON array of
/// `{"id", "name"}` objects in catalog order.
///
/// The list comes from the same validated catalog the player draws from, so
/// the picker cannot offer an attractor the player would refuse.
pub fn catalog_json() -> Result<String, BridgeError> {
    catalog_export::catalog_json().map_err(|error| match error {
        CatalogExportError::Catalog(error) => BridgeError::Catalog(error),
        CatalogExportError::Encode(error) => BridgeError::Encode(error),
    })
}

/// The settings a wallpaper asks for, from the fields the picker stored.
///
/// A blank pin is the "random each time" choice; an unknown pin is handled
/// the same way when the selection is built. Pool ids pass through as
/// written — the shared resolver trims, deduplicates and orders them in
/// catalog order. A blank colour mode keeps the mode sampled with the
/// selection; an unknown name drops only the mode with one warning, because
/// Android preferences are written field by field, so a stale mode must not
/// discard the user's pin and pool (the file loader's whole-model rule does
/// not apply here).
pub fn settings_from_fields(
    pin: &str,
    pool: &[String],
    color_mode: &str,
    show_overlay: bool,
) -> Settings {
    let pin = pin.trim();
    let mode = color_mode.trim();
    let color_mode = if mode.is_empty() {
        None
    } else {
        let parsed = TraceColorMode::from_name(mode);
        if parsed.is_none() {
            log::warn!("ignoring unknown Android colour mode '{mode}'");
        }
        parsed
    };
    Settings {
        attractor: (!pin.is_empty()).then(|| pin.to_owned()),
        attractors: pool.to_vec(),
        color_mode,
        show_overlay,
    }
}

/// Turn the frame interval the wallpaper thread measured into seconds.
///
/// A non-positive interval — the first frame, or a clock that jumped
/// backwards — becomes zero, so the player never steps backwards.
pub fn seconds_from_nanos(elapsed_nanos: i64) -> f64 {
    elapsed_nanos.max(0) as f64 / 1_000_000_000.0
}

/// A seed for one wallpaper session.
///
/// The Kotlin side passes the value it stored or zero; zero means "invent
/// one", exactly like the C ABI's `seed` field, so every activation draws a
/// new attractor without the Android shell keeping a counter.
pub fn resolve_seed(seed: i64) -> u64 {
    if seed == 0 { time_seed() } else { seed as u64 }
}

#[cfg(test)]
mod tests {
    use attractor_core::{SplitMix64, TraceColorMode};

    use super::*;

    #[test]
    fn a_blank_pin_means_random() {
        let settings = settings_from_fields("  ", &[], "", true);
        assert_eq!(settings.attractor, None);
        assert!(settings.attractors.is_empty());
        assert_eq!(settings.color_mode, None);
        assert!(settings.show_overlay);
    }

    #[test]
    fn a_pin_is_trimmed_and_kept() {
        assert_eq!(
            settings_from_fields(" lorenz ", &[], "", true)
                .attractor
                .as_deref(),
            Some("lorenz")
        );
    }

    #[test]
    fn the_pool_passes_through_as_written() {
        let settings =
            settings_from_fields("", &[" lorenz ".to_owned(), "aizawa".to_owned()], "", false);
        assert_eq!(settings.attractors, [" lorenz ", "aizawa"]);
        assert!(!settings.show_overlay);
    }

    #[test]
    fn a_known_colour_mode_is_parsed() {
        assert_eq!(
            settings_from_fields("", &[], "age", true).color_mode,
            Some(TraceColorMode::Age)
        );
    }

    #[test]
    fn an_unknown_colour_mode_falls_back_to_sampled_and_keeps_the_rest() {
        let settings = settings_from_fields("lorenz", &["lorenz".to_owned()], "rainbow", false);
        assert_eq!(settings.attractor.as_deref(), Some("lorenz"));
        assert_eq!(settings.attractors, ["lorenz"]);
        assert_eq!(settings.color_mode, None);
        assert!(!settings.show_overlay);
    }

    #[test]
    fn a_pin_outside_the_pool_still_wins() {
        let catalog = selection::validated_catalog().expect("the bundled catalog validates");
        let settings = settings_from_fields("hadley", &["lorenz".to_owned()], "", true);
        let mut rng = SplitMix64::new(3);
        let selection =
            selection::choose(&settings, &catalog, &mut rng).expect("the selection is built");
        assert_eq!(selection.descriptor.id, "hadley");
    }

    #[test]
    fn a_frame_interval_becomes_seconds() {
        assert_eq!(seconds_from_nanos(16_666_667), 0.016_666_667);
        assert_eq!(seconds_from_nanos(1_000_000_000), 1.0);
    }

    #[test]
    fn a_non_positive_interval_is_zero() {
        assert_eq!(seconds_from_nanos(0), 0.0);
        assert_eq!(seconds_from_nanos(-5), 0.0);
    }

    #[test]
    fn an_explicit_seed_is_kept() {
        assert_eq!(resolve_seed(42), 42);
        assert_eq!(resolve_seed(-1), u64::MAX);
    }

    #[test]
    fn a_zero_seed_invents_one() {
        assert_ne!(resolve_seed(0), 0);
    }
}
