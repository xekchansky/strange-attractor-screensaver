//! Changes sent by the page's live-controls panel.

use attractor_core::{SimulationSettingsOverride, TraceColorMode};
use attractor_player::OverlayParts;
use serde_json::Value;

/// A partial update from the panel: every field is optional.
#[derive(Debug, Default, PartialEq)]
pub struct DemoChanges {
    /// Simulation hyperparameter overrides.
    pub settings: SimulationSettingsOverride,
    /// Attractor coefficient overrides.
    pub parameters: Vec<(String, f64)>,
    /// Explicit health-check state.
    pub health: Option<bool>,
    /// The complete set of overlay groups, when the panel changed them.
    pub overlay: Option<OverlayParts>,
}

/// Parse the panel's JSON payload.
///
/// The payload is produced by our own page, so malformed input is an error
/// rather than being silently ignored like a hand-written URL.
pub fn parse(json: &str) -> Result<DemoChanges, String> {
    let value: Value =
        serde_json::from_str(json).map_err(|error| format!("invalid JSON: {error}"))?;
    let object = value
        .as_object()
        .ok_or_else(|| "the payload must be a JSON object".to_string())?;
    let mut changes = DemoChanges::default();

    if let Some(settings) = object.get("settings") {
        let settings = settings
            .as_object()
            .ok_or_else(|| "settings must be an object".to_string())?;
        for (key, value) in settings {
            match key.as_str() {
                "step" => changes.settings.step_size = Some(number(value, "step")?),
                "speed" => changes.settings.simulation_speed = Some(number(value, "speed")?),
                "cam" => changes.settings.camera_rotation_speed = Some(number(value, "cam")?),
                "cspeed" => changes.settings.trail_color_speed = Some(number(value, "cspeed")?),
                "trail" => changes.settings.trail_length = Some(integer(value, "trail")?),
                "mode" => {
                    let name = value
                        .as_str()
                        .ok_or_else(|| "mode must be a string".to_string())?;
                    changes.settings.color_mode = Some(
                        TraceColorMode::from_name(name)
                            .ok_or_else(|| format!("unknown colour mode '{name}'"))?,
                    );
                }
                _ => {}
            }
        }
    }

    if let Some(parameters) = object.get("parameters") {
        let parameters = parameters
            .as_object()
            .ok_or_else(|| "parameters must be an object".to_string())?;
        for (name, value) in parameters {
            changes
                .parameters
                .push((name.clone(), number(value, name)?));
        }
    }

    if let Some(overlay) = object.get("overlay") {
        let entries = overlay
            .as_array()
            .ok_or_else(|| "overlay must be an array".to_string())?;
        let mut names = Vec::with_capacity(entries.len());
        for entry in entries {
            names.push(
                entry
                    .as_str()
                    .ok_or_else(|| "overlay entries must be strings".to_string())?,
            );
        }
        changes.overlay = Some(OverlayParts::from_names(names));
    }

    if let Some(health) = object.get("health") {
        changes.health = Some(
            health
                .as_bool()
                .ok_or_else(|| "health must be a boolean".to_string())?,
        );
    }

    Ok(changes)
}

fn number(value: &Value, name: &str) -> Result<f64, String> {
    let number = value
        .as_f64()
        .ok_or_else(|| format!("{name} must be a number"))?;
    if !number.is_finite() {
        return Err(format!("{name} must be finite"));
    }
    Ok(number)
}

fn integer(value: &Value, name: &str) -> Result<i64, String> {
    value
        .as_i64()
        .ok_or_else(|| format!("{name} must be an integer"))
}

#[cfg(test)]
mod tests {
    use attractor_core::TraceColorMode;

    use super::*;

    #[test]
    fn settings_parameters_and_health_are_parsed() {
        let changes = parse(
            r#"{"settings":{"step":0.006,"mode":"age"},"parameters":{"r":27.5},"health":false}"#,
        )
        .expect("the payload parses");
        assert_eq!(changes.settings.step_size, Some(0.006));
        assert_eq!(changes.settings.color_mode, Some(TraceColorMode::Age));
        assert_eq!(changes.parameters, vec![("r".to_string(), 27.5)]);
        assert_eq!(changes.health, Some(false));
    }

    #[test]
    fn absent_keys_mean_no_change() {
        assert_eq!(
            parse("{}").expect("the payload parses"),
            DemoChanges::default()
        );
    }

    #[test]
    fn malformed_payloads_are_errors() {
        assert!(parse("not json").is_err());
        assert!(parse(r#"{"settings":{"step":"fast"}}"#).is_err());
        assert!(parse(r#"{"settings":{"trail":1.5}}"#).is_err());
        assert!(parse(r#"{"settings":{"mode":"rainbow"}}"#).is_err());
        assert!(parse(r#"{"health":1}"#).is_err());
        assert!(parse(r#"{"parameters":{"r":"high"}}"#).is_err());
    }

    #[test]
    fn the_overlay_array_is_parsed() {
        let changes = parse(r#"{"overlay":["name","state"]}"#).expect("the payload parses");
        assert_eq!(
            changes.overlay,
            Some(OverlayParts {
                name: true,
                state: true,
                ..OverlayParts::EMPTY
            })
        );
        assert_eq!(
            parse(r#"{"overlay":[]}"#)
                .expect("the payload parses")
                .overlay,
            Some(OverlayParts::EMPTY)
        );
        assert!(parse(r#"{"overlay":"name"}"#).is_err());
        assert!(parse(r#"{"overlay":[1]}"#).is_err());
    }
}
