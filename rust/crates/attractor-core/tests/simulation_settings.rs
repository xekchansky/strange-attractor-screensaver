//! The override layer on top of the concrete simulation settings.

use attractor_core::{SimulationSettings, SimulationSettingsOverride, TraceColorMode};

fn base() -> SimulationSettings {
    SimulationSettings::new(0.005, 1.5, 0.2, 0.1, 6000, TraceColorMode::Trail)
}

#[test]
fn an_empty_override_keeps_every_base_value() {
    assert!(SimulationSettingsOverride::empty().is_empty());
    assert_eq!(SimulationSettingsOverride::empty().apply(base()), base());
}

#[test]
fn each_field_replaces_only_its_own_value() {
    let override_ = SimulationSettingsOverride {
        step_size: Some(0.004),
        trail_length: Some(2_000),
        color_mode: Some(TraceColorMode::Age),
        ..SimulationSettingsOverride::default()
    };
    let settings = override_.apply(base());
    assert_eq!(settings.step_size, 0.004);
    assert_eq!(settings.trail_length, 2_000);
    assert_eq!(settings.color_mode, TraceColorMode::Age);
    assert_eq!(settings.simulation_speed, base().simulation_speed);
    assert_eq!(settings.camera_rotation_speed, base().camera_rotation_speed);
    assert_eq!(settings.trail_color_speed, base().trail_color_speed);
    assert!(!override_.is_empty());
}
