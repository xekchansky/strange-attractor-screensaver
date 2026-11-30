//! Sampled-run safety for every bundled attractor.
//!
//! The permanent test keeps every attractor finite and bounded over sampled
//! parameters. The chaos verdict is a manual tuning tool: the legacy catalog
//! contains known non-chaotic islands (the runtime monitor restarts them), so
//! asserting chaos over random samples would fail history, not the new code.

use attractor_core::{
    AttractorDescriptor, AttractorEngine, AttractorSelection, IntegrationMethod,
    SimulationHealthMonitor, SplitMix64, catalog, randomizer,
};

/// Long enough to expose a stiff range that needs a smaller step.
const STEPS: usize = 12_000;
/// Deterministic seeds, so the tests never flake.
const SEEDS: u64 = 4;
/// Same divergence ceiling the runtime monitor uses.
const LIMIT: f64 = 1e6;

fn selection(descriptor: &AttractorDescriptor, seed: u64) -> AttractorSelection {
    let mut rng = SplitMix64::new(seed);
    randomizer::select_attractor(descriptor, &mut rng)
        .unwrap_or_else(|error| panic!("{}: cannot sample: {error}", descriptor.id))
}

fn engine(selection: &AttractorSelection) -> AttractorEngine {
    AttractorEngine::new(
        selection.build_model().unwrap_or_else(|error| {
            panic!("{}: cannot build model: {error}", selection.descriptor.id)
        }),
        selection.initial_state,
        IntegrationMethod::RungeKutta4,
        selection.settings.step_size,
        16,
    )
}

#[test]
fn every_bundled_attractor_stays_finite_across_sampled_parameters() {
    let descriptors = catalog::bundled().expect("the embedded catalog decodes");
    let mut failures = Vec::new();

    for descriptor in &descriptors {
        for seed in 0..SEEDS {
            let selection = selection(descriptor, seed);
            let mut engine = engine(&selection);
            for step in 0..STEPS {
                match engine.advance() {
                    Ok(state)
                        if state.x.is_finite()
                            && state.y.is_finite()
                            && state.z.is_finite()
                            && state.x.abs() <= LIMIT
                            && state.y.abs() <= LIMIT
                            && state.z.abs() <= LIMIT => {}
                    Ok(state) => {
                        failures.push(format!(
                            "{} seed {seed} step {step}: diverged ({}, {}, {})",
                            descriptor.id, state.x, state.y, state.z
                        ));
                        break;
                    }
                    Err(error) => {
                        failures.push(format!(
                            "{} seed {seed} step {step}: advance failed: {error}",
                            descriptor.id
                        ));
                        break;
                    }
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "unhealthy sampled runs:\n{}",
        failures.join("\n")
    );
}

/// Manual chaos tuning: run with
/// `cargo test -p attractor-core --test catalog_health -- --ignored --nocapture`
/// and require the newly added id to be absent from the report. Legacy ids may
/// appear: their ranges ship with non-chaotic islands by design.
#[test]
#[ignore = "manual chaos tuning; legacy ranges contain non-chaotic islands"]
fn report_runs_the_monitor_rejects() {
    let descriptors = catalog::bundled().expect("the embedded catalog decodes");
    for descriptor in &descriptors {
        for seed in 0..SEEDS {
            let selection = selection(descriptor, seed);
            let mut engine = engine(&selection);
            let mut monitor = SimulationHealthMonitor::default();
            for step in 0..STEPS {
                let state = match engine.advance() {
                    Ok(state) => state,
                    Err(error) => {
                        println!(
                            "{} seed {seed} step {step}: advance failed: {error}",
                            descriptor.id
                        );
                        break;
                    }
                };
                if let Some(issue) = monitor.observe(state) {
                    println!("{} seed {seed} step {step}: {issue:?}", descriptor.id);
                    break;
                }
            }
        }
    }
}
