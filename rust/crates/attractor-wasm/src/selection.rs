//! Turns the URL options into one concrete run.

use attractor_core::randomizer::{self, RandomizerError};
use attractor_core::{
    AttractorDescriptor, AttractorSelection, SimulationSettings, SimulationSettingsOverride,
    SplitMix64,
};

use crate::options::DemoOptions;

/// A demo run: the sampled selection, the effective one and the seed.
#[derive(Debug, Clone)]
pub struct DemoRun {
    /// Seed that drives the parameter sampling and the camera.
    pub seed: u64,
    /// The selection as the randomizer sampled it, before URL overrides.
    pub base: AttractorSelection,
    /// Everything the player needs to start, with overrides applied.
    pub selection: AttractorSelection,
}

/// Apply the URL overrides on top of the sampled settings, bounded by the
/// descriptor's declared ranges.
///
/// Clamping is the demo's guard rail: a crafted link cannot set a step size
/// far outside the validated range or a trail length that would allocate
/// unbounded memory.
pub fn clamped_settings(
    descriptor: &AttractorDescriptor,
    base: SimulationSettings,
    overrides: &SimulationSettingsOverride,
) -> SimulationSettings {
    let settings = overrides.apply(base);
    let simulation = &descriptor.simulation;
    SimulationSettings::new(
        settings
            .step_size
            .clamp(simulation.step_size.min, simulation.step_size.max),
        settings.simulation_speed.clamp(
            simulation.simulation_speed.min,
            simulation.simulation_speed.max,
        ),
        settings.camera_rotation_speed.clamp(
            simulation.camera_rotation_speed.min,
            simulation.camera_rotation_speed.max,
        ),
        settings.trail_color_speed.clamp(
            simulation.trail_color_speed.min,
            simulation.trail_color_speed.max,
        ),
        settings
            .trail_length
            .clamp(simulation.trail_length.min, simulation.trail_length.max),
        settings.color_mode,
    )
}

/// Build the run described by `options`.
///
/// A named attractor samples its parameters, hyperparameters and initial
/// state from the descriptor's declared ranges, exactly like the screensaver's
/// random selection — the seed decides which point of the range is used. An
/// unknown or missing id draws a whole random attractor from `catalog`.
/// `fallback_seed` is used when the URL carries no seed.
pub fn build(
    catalog: &[AttractorDescriptor],
    options: &DemoOptions,
    fallback_seed: u64,
) -> Result<DemoRun, RandomizerError> {
    let seed = options.seed.unwrap_or(fallback_seed);
    let mut rng = SplitMix64::new(seed);
    let named = options
        .attractor
        .as_deref()
        .and_then(|id| catalog.iter().find(|descriptor| descriptor.id == id));
    let base = match named {
        Some(descriptor) => randomizer::select_attractor(descriptor, &mut rng)?,
        None => randomizer::select_from_catalog(catalog, &mut rng)?,
    };

    let settings = clamped_settings(&base.descriptor, base.settings, &options.settings);
    let settings = if settings.validation_issues().is_empty() {
        settings
    } else {
        base.settings
    };
    let mut parameters = base.parameters.clone();
    for (name, value) in &options.parameters {
        if base
            .descriptor
            .parameters
            .iter()
            .any(|declared| &declared.name == name)
        {
            parameters.insert(name.clone(), *value);
        }
    }
    let selection = AttractorSelection::new(
        base.descriptor.clone(),
        parameters,
        settings,
        base.initial_state,
    );
    Ok(DemoRun {
        seed,
        base,
        selection,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::{Backend, DemoOptions};
    use attractor_core::{SimulationSettingsOverride, TraceColorMode};

    fn catalog() -> Vec<AttractorDescriptor> {
        attractor_core::catalog::bundled().expect("the bundled catalog decodes")
    }

    #[test]
    fn a_named_attractor_is_selected_from_its_own_descriptor() {
        let options = DemoOptions {
            attractor: Some("lorenz".to_string()),
            seed: Some(42),
            backend: Backend::Auto,
            ..DemoOptions::default()
        };
        let run = build(&catalog(), &options, 0).expect("the run builds");
        assert_eq!(run.selection.descriptor.id, "lorenz");
        assert_eq!(run.seed, 42);
    }

    #[test]
    fn the_same_seed_reproduces_the_same_run() {
        let options = DemoOptions {
            attractor: Some("chua".to_string()),
            seed: Some(7),
            backend: Backend::Auto,
            ..DemoOptions::default()
        };
        let first = build(&catalog(), &options, 0).expect("the run builds");
        let second = build(&catalog(), &options, 0).expect("the run builds");
        assert_eq!(first.selection, second.selection);
    }

    #[test]
    fn different_seeds_sample_different_parameters() {
        let catalog = catalog();
        let mut seeds = (0..8).map(|seed| {
            let options = DemoOptions {
                attractor: Some("lorenz".to_string()),
                seed: Some(seed),
                backend: Backend::Auto,
                ..DemoOptions::default()
            };
            build(&catalog, &options, 0)
                .expect("the run builds")
                .selection
                .parameters
        });
        let first = seeds.next().expect("one run");
        assert!(
            seeds.any(|parameters| parameters != first),
            "eight seeds all produced the same parameters"
        );
    }

    #[test]
    fn an_unknown_id_falls_back_to_a_random_attractor() {
        let options = DemoOptions {
            attractor: Some("no-such-attractor".to_string()),
            seed: Some(3),
            backend: Backend::Auto,
            ..DemoOptions::default()
        };
        let run = build(&catalog(), &options, 0).expect("the run builds");
        assert!(!run.selection.descriptor.id.is_empty());
    }

    #[test]
    fn the_fallback_seed_is_used_when_the_url_has_none() {
        let options = DemoOptions {
            attractor: Some("aizawa".to_string()),
            seed: None,
            backend: Backend::Auto,
            ..DemoOptions::default()
        };
        let run = build(&catalog(), &options, 99).expect("the run builds");
        assert_eq!(run.seed, 99);
        let explicit = DemoOptions {
            seed: Some(99),
            ..options
        };
        assert_eq!(
            run.selection,
            build(&catalog(), &explicit, 0)
                .expect("the run builds")
                .selection
        );
    }

    #[test]
    fn overrides_are_clamped_to_the_descriptor_ranges() {
        let catalog = catalog();
        let options = DemoOptions {
            attractor: Some("lorenz".to_string()),
            seed: Some(42),
            settings: SimulationSettingsOverride {
                step_size: Some(100.0),
                trail_length: Some(i64::MAX),
                color_mode: Some(TraceColorMode::Age),
                ..SimulationSettingsOverride::default()
            },
            ..DemoOptions::default()
        };
        let run = build(&catalog, &options, 0).expect("the run builds");
        assert_eq!(run.selection.settings.step_size, 0.01);
        assert_eq!(run.selection.settings.trail_length, 8_000);
        assert_eq!(run.selection.settings.color_mode, TraceColorMode::Age);
    }

    #[test]
    fn the_base_stays_the_sampled_selection() {
        let catalog = catalog();
        let plain = build(
            &catalog,
            &DemoOptions {
                attractor: Some("lorenz".to_string()),
                seed: Some(42),
                ..DemoOptions::default()
            },
            0,
        )
        .expect("the run builds");
        let overridden = build(
            &catalog,
            &DemoOptions {
                attractor: Some("lorenz".to_string()),
                seed: Some(42),
                parameters: vec![("r".to_string(), 30.0)],
                ..DemoOptions::default()
            },
            0,
        )
        .expect("the run builds");

        assert_eq!(overridden.base, plain.selection);
        assert_eq!(overridden.selection.parameters["r"], 30.0);
        assert_ne!(overridden.selection, overridden.base);
    }

    #[test]
    fn unknown_parameter_names_are_dropped() {
        let catalog = catalog();
        let run = build(
            &catalog,
            &DemoOptions {
                attractor: Some("lorenz".to_string()),
                seed: Some(42),
                parameters: vec![("nope".to_string(), 1.0)],
                ..DemoOptions::default()
            },
            0,
        )
        .expect("the run builds");
        assert_eq!(run.selection, run.base);
    }
}
