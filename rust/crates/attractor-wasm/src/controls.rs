//! The panel state the page renders: current and sampled values plus ranges.

use attractor_core::{AttractorSelection, TraceColorMode};
use attractor_player::OverlayParts;
use serde_json::{Value, json};

/// Serialize everything the live-controls panel needs.
///
/// `base` is the selection as the seed sampled it and `current` the running
/// one after overrides, so every control can show the value, its default and
/// the range it may move in.
pub fn controls_json(
    base: &AttractorSelection,
    current: &AttractorSelection,
    health: bool,
    overlay: OverlayParts,
) -> String {
    let simulation = &current.descriptor.simulation;
    let current_settings = current.settings;
    let base_settings = base.settings;
    let settings = json!({
        "step": float_field(
            current_settings.step_size,
            base_settings.step_size,
            simulation.step_size.min,
            simulation.step_size.max,
        ),
        "speed": float_field(
            current_settings.simulation_speed,
            base_settings.simulation_speed,
            simulation.simulation_speed.min,
            simulation.simulation_speed.max,
        ),
        "cam": float_field(
            current_settings.camera_rotation_speed,
            base_settings.camera_rotation_speed,
            simulation.camera_rotation_speed.min,
            simulation.camera_rotation_speed.max,
        ),
        "cspeed": float_field(
            current_settings.trail_color_speed,
            base_settings.trail_color_speed,
            simulation.trail_color_speed.min,
            simulation.trail_color_speed.max,
        ),
        "trail": count_field(
            current_settings.trail_length,
            base_settings.trail_length,
            simulation.trail_length.min,
            simulation.trail_length.max,
        ),
    });
    let parameters: Vec<Value> = current
        .descriptor
        .parameters
        .iter()
        .map(|parameter| {
            json!({
                "name": parameter.name,
                "value": current.parameters.get(&parameter.name).copied().unwrap_or_default(),
                "base": base.parameters.get(&parameter.name).copied().unwrap_or_default(),
                "min": parameter.min,
                "max": parameter.max,
            })
        })
        .collect();
    json!({
        "attractor": {
            "id": current.descriptor.id,
            "name": current.descriptor.name,
        },
        "health": health,
        "overlay": overlay.names(),
        "modes": TraceColorMode::ALL
            .iter()
            .map(|mode| mode.as_str())
            .collect::<Vec<_>>(),
        "color_mode": {
            "value": current.settings.color_mode.as_str(),
            "base": base.settings.color_mode.as_str(),
        },
        "settings": settings,
        "parameters": parameters,
    })
    .to_string()
}

fn float_field(value: f64, base: f64, min: f64, max: f64) -> Value {
    json!({ "value": value, "base": base, "min": min, "max": max })
}

fn count_field(value: i64, base: i64, min: i64, max: i64) -> Value {
    json!({ "value": value, "base": base, "min": min, "max": max })
}

#[cfg(test)]
mod tests {
    use attractor_player::OverlayParts;
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn the_controls_describe_the_current_and_sampled_state() {
        let base = attractor_core::DebugConfig::selection(
            "lorenz",
            &attractor_core::catalog::bundled().expect("catalog decodes"),
        )
        .expect("the selection builds");
        let mut current = base.clone();
        current.settings.step_size = 0.004;
        current.parameters.insert("r".to_string(), 30.0);

        let overlay = OverlayParts::from_names(["name", "state"]);
        let parsed: Value = serde_json::from_str(&controls_json(&base, &current, false, overlay))
            .expect("the output is valid JSON");

        assert_eq!(parsed["attractor"]["id"], "lorenz");
        assert_eq!(parsed["health"], false);
        assert_eq!(parsed["overlay"], json!(["name", "state"]));
        assert_eq!(parsed["modes"], json!(["trail", "age", "depth", "spatial"]));
        assert_eq!(
            parsed["color_mode"]["value"],
            current.settings.color_mode.as_str()
        );
        assert_eq!(
            parsed["color_mode"]["base"],
            base.settings.color_mode.as_str()
        );
        assert_eq!(parsed["settings"]["step"]["value"], 0.004);
        assert_eq!(parsed["settings"]["step"]["base"], base.settings.step_size);
        assert_eq!(parsed["settings"]["step"]["min"], 0.004);
        assert_eq!(parsed["settings"]["step"]["max"], 0.01);
        assert_eq!(parsed["settings"]["trail"]["min"], 2_000);
        let lorenz_r = parsed["parameters"]
            .as_array()
            .expect("parameters is an array")
            .iter()
            .find(|entry| entry["name"] == "r")
            .expect("lorenz has r");
        assert_eq!(lorenz_r["value"], 30.0);
        assert_eq!(lorenz_r["base"], base.parameters["r"]);
        assert_eq!(lorenz_r["min"], 24.0);
        assert_eq!(lorenz_r["max"], 30.0);
    }
}
