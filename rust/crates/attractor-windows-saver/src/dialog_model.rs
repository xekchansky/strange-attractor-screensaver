//! The settings window's decisions, kept out of the Win32 layer.
//!
//! Every function here is a pure mapping between the saved settings and the
//! controls the window shows, so the rules are unit-tested on every
//! development OS while `windows::dialog` only moves data between the
//! controls and these functions.

use attractor_core::{AttractorDescriptor, TraceColorMode};
use attractor_shell::Settings;

/// Whether each catalog entry is checked in the pool list.
///
/// The pool goes through the same resolver the runtime uses, so stale ids
/// check every box exactly as they run the whole catalog.
pub fn checked_from_pool(catalog: &[AttractorDescriptor], pool: &[String]) -> Vec<bool> {
    let settings = Settings {
        attractors: pool.to_vec(),
        ..Settings::default()
    };
    let resolved = settings.resolve_pool(catalog);
    catalog
        .iter()
        .map(|descriptor| resolved.iter().any(|resolved| resolved.id == descriptor.id))
        .collect()
}

/// The pool to save from the check state.
///
/// Nothing or everything checked means "every attractor", which the file
/// spells as an absent pool.
pub fn pool_from_checks(catalog: &[AttractorDescriptor], checked: &[bool]) -> Option<Vec<String>> {
    let checked_count = checked.iter().filter(|checked| **checked).count();
    if checked_count == 0 || checked_count == checked.len() {
        return None;
    }
    Some(
        catalog
            .iter()
            .zip(checked)
            .filter(|(_, checked)| **checked)
            .map(|(descriptor, _)| descriptor.id.clone())
            .collect(),
    )
}

/// The colour mode combo's entries, starting with "keep the attractor's own".
pub fn color_mode_entries() -> [(Option<TraceColorMode>, &'static str); 5] {
    [
        (None, "Attractor default"),
        (
            Some(TraceColorMode::Trail),
            "Trail (rainbow along the trace)",
        ),
        (Some(TraceColorMode::Age), "Age (black to white fade)"),
        (Some(TraceColorMode::Depth), "Depth (distance to camera)"),
        (
            Some(TraceColorMode::Spatial),
            "Spatial (x/y/z as red/green/blue)",
        ),
    ]
}

/// The combo index of a saved colour mode.
pub fn color_mode_index(mode: Option<TraceColorMode>) -> usize {
    color_mode_entries()
        .iter()
        .position(|(entry, _)| *entry == mode)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use attractor_core::catalog;

    fn test_catalog() -> Vec<AttractorDescriptor> {
        ["lorenz", "aizawa", "hadley"]
            .into_iter()
            .map(|id| {
                let mut descriptor = catalog::bundled().expect("the catalog decodes").remove(0);
                descriptor.id = id.to_owned();
                descriptor
            })
            .collect()
    }

    #[test]
    fn checks_follow_the_pool() {
        let checks = checked_from_pool(&test_catalog(), &["hadley".to_owned()]);
        assert_eq!(checks, [false, false, true]);
    }

    #[test]
    fn stale_pool_ids_check_every_entry() {
        let checks = checked_from_pool(&test_catalog(), &["gone".to_owned()]);
        assert_eq!(checks, [true, true, true]);
    }

    #[test]
    fn all_or_none_checked_saves_no_pool() {
        let catalog = test_catalog();
        assert_eq!(pool_from_checks(&catalog, &[true, true, true]), None);
        assert_eq!(pool_from_checks(&catalog, &[false, false, false]), None);
    }

    #[test]
    fn a_subset_saves_in_catalog_order() {
        let pool =
            pool_from_checks(&test_catalog(), &[false, true, true]).expect("a subset is a pool");
        assert_eq!(pool, ["aizawa", "hadley"]);
    }

    #[test]
    fn the_colour_mode_entries_start_with_the_default() {
        let entries = color_mode_entries();
        assert_eq!(entries[0], (None, "Attractor default"));
        assert_eq!(entries.len(), TraceColorMode::ALL.len() + 1);
        assert_eq!(color_mode_index(None), 0);
        assert_eq!(color_mode_index(Some(TraceColorMode::Age)), 2);
    }
}
