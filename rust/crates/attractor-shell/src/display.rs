//! One display: a player and the swap chain it presents into.
//!
//! Every shell owns one [`Display`] per surface and drives it with
//! [`Display::draw`] on a 60 Hz cadence. The simulation, camera, ribbon and
//! overlay stay inside `attractor-player`; this type only wires them to a swap
//! chain, which the platform shells create from their own window handles.

use std::error::Error;
use std::fmt;

use attractor_core::{AttractorDescriptor, SplitMix64};
use attractor_gpu::{GpuContext, SurfaceTarget};
use attractor_player::{Player, PlayerOptions};

use crate::selection;
use crate::settings::Settings;

/// A failure while creating or driving a display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayError {
    message: String,
}

impl DisplayError {
    /// Build an error with a human-readable message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for DisplayError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for DisplayError {}

/// One display's player and swap chain.
pub struct Display {
    player: Player,
    target: SurfaceTarget,
    width: u32,
    height: u32,
    reporting_failure: bool,
}

impl Display {
    /// Build the player for an existing swap chain.
    ///
    /// `seed` seeds the attractor, its parameters and the camera, so two
    /// displays of one session draw different attractors.
    pub fn new(
        target: SurfaceTarget,
        width: u32,
        height: u32,
        overlay_scale: f32,
        settings: &Settings,
        catalog: &[AttractorDescriptor],
        seed: u64,
    ) -> Result<Self, DisplayError> {
        if width == 0 || height == 0 {
            return Err(DisplayError::new("a display has no pixels"));
        }
        let mut rng = SplitMix64::new(seed);
        let selection = selection::choose(settings, catalog, &mut rng)
            .map_err(|error| DisplayError::new(error.to_string()))?;
        // Restarts draw from the same pool as the first selection, so an
        // attractor the user excluded never takes the screen.
        let restart_catalog = settings.resolve_pool(catalog);
        let options = PlayerOptions {
            width,
            height,
            overlay_scale,
            show_overlay: settings.show_overlay,
            color_mode: settings.color_mode,
            ..PlayerOptions::default()
        };
        let player = Player::new(selection, restart_catalog, options, rng)
            .map_err(|error| DisplayError::new(error.to_string()))?;
        Ok(Self {
            player,
            target,
            width,
            height,
            reporting_failure: false,
        })
    }

    /// Advance this display by `dt` seconds and present the frame.
    ///
    /// A surface that cannot hand out a frame (a timeout, an occluded window)
    /// is not an error; the next tick tries again.
    pub fn draw(&mut self, context: &GpuContext, dt: f64) {
        if self.width == 0 || self.height == 0 {
            return;
        }
        let result = match self.player.tick(dt) {
            Ok(_) => self.player.render_to_surface(context, &mut self.target),
            Err(error) => Err(error),
        };
        match result {
            Ok(()) => self.reporting_failure = false,
            Err(error) => {
                if !self.reporting_failure {
                    log::warn!("cannot draw the attractor: {error}");
                    self.reporting_failure = true;
                }
            }
        }
    }

    /// Retarget the player after a window resize.
    ///
    /// The swap chain catches up on the next [`Display::draw`], so a burst of
    /// configure events costs nothing until a frame is actually drawn.
    pub fn resize(&mut self, width: u32, height: u32, overlay_scale: f32) {
        if width == 0 || height == 0 {
            self.width = width;
            self.height = height;
            return;
        }
        self.width = width;
        self.height = height;
        if let Err(error) = self.player.resize(width, height, overlay_scale) {
            log::warn!("cannot resize the attractor player: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_error_carries_its_message() {
        let error = DisplayError::new("a display has no pixels");
        assert_eq!(error.to_string(), "a display has no pixels");
    }
}
