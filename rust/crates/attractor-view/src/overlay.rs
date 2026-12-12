//! Corner-overlay content: attractor name, formulas, parameters and position.

use attractor_core::{AttractorSelection, State};

/// Which groups of lines the overlay shows.
///
/// All groups are on by default; the web demo exposes them as checkboxes and
/// carries the selection in the URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayParts {
    /// The attractor's display name.
    pub name: bool,
    /// The three derivative formulas.
    pub formulas: bool,
    /// The concrete coefficient values.
    pub parameters: bool,
    /// The live `(x, y, z)` state.
    pub state: bool,
}

impl OverlayParts {
    /// Every group.
    pub const ALL: Self = Self {
        name: true,
        formulas: true,
        parameters: true,
        state: true,
    };

    /// No groups; the overlay is empty.
    pub const EMPTY: Self = Self {
        name: false,
        formulas: false,
        parameters: false,
        state: false,
    };

    /// Whether every group is off.
    pub const fn is_empty(&self) -> bool {
        !self.name && !self.formulas && !self.parameters && !self.state
    }

    /// Build the parts from the stable names, ignoring unknown ones.
    pub fn from_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut parts = Self::EMPTY;
        for name in names {
            match name {
                "name" => parts.name = true,
                "formulas" => parts.formulas = true,
                "parameters" => parts.parameters = true,
                "state" => parts.state = true,
                _ => {}
            }
        }
        parts
    }

    /// The enabled names, in a stable order.
    pub fn names(self) -> Vec<&'static str> {
        let mut names = Vec::new();
        if self.name {
            names.push("name");
        }
        if self.formulas {
            names.push("formulas");
        }
        if self.parameters {
            names.push("parameters");
        }
        if self.state {
            names.push("state");
        }
        names
    }
}

impl Default for OverlayParts {
    fn default() -> Self {
        Self::ALL
    }
}

/// The multi-line text shown in the corner of the screen: the attractor name,
/// its formulas, the concrete parameter values and the current state (the
/// position of the newest trace point).
///
/// The native renderer draws it; the web demo renders the same lines as a DOM
/// overlay, so the content model lives here, free of any text API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayModel {
    lines: Vec<String>,
}

impl OverlayModel {
    /// Build the full overlay for `selection` at the live `state`.
    pub fn new(selection: &AttractorSelection, state: State) -> Self {
        Self::with_parts(selection, state, OverlayParts::ALL)
    }

    /// Build the overlay with only the requested groups.
    pub fn with_parts(selection: &AttractorSelection, state: State, parts: OverlayParts) -> Self {
        let descriptor = &selection.descriptor;
        let mut lines = Vec::new();

        if parts.name {
            lines.push(descriptor.name.clone());
        }
        if parts.formulas {
            lines.push(format!("dX/dt = {}", descriptor.dx));
            lines.push(format!("dY/dt = {}", descriptor.dy));
            lines.push(format!("dZ/dt = {}", descriptor.dz));
        }
        if parts.parameters {
            // An attractor without coefficients keeps its empty line when the
            // group is on: the Swift overlay printed the same blank row, and
            // the golden content is part of the view contract.
            let mut names: Vec<&String> = selection.parameters.keys().collect();
            names.sort();
            lines.push(
                names
                    .into_iter()
                    .map(|name| format!("{name} = {}", Self::format(selection.parameters[name])))
                    .collect::<Vec<_>>()
                    .join("   "),
            );
        }
        if parts.state {
            lines.push(format!(
                "(x, y, z) = ({}, {}, {})",
                Self::format(state.x),
                Self::format(state.y),
                Self::format(state.z)
            ));
        }

        Self { lines }
    }

    /// The overlay lines, top to bottom.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The overlay text, one line per entry.
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    /// Format a value the way the Swift overlay does (`%.3f`).
    ///
    /// Non-finite values are spelled the way C's `printf` spells them, so a
    /// briefly diverged state shows `nan` rather than Rust's `NaN`.
    fn format(value: f64) -> String {
        if value.is_nan() {
            "nan".to_string()
        } else if value.is_infinite() {
            if value > 0.0 { "inf" } else { "-inf" }.to_string()
        } else {
            format!("{value:.3}")
        }
    }
}
