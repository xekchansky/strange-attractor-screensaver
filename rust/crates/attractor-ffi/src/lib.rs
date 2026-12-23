//! C ABI over the player, used by the macOS `.saver` and the Android JNI
//! bridge.
//!
//! The interface is deliberately small: a host creates one player per
//! surface, ticks it with the wall-clock frame interval, renders into a pixel
//! buffer, resizes the surface and destroys the player. Every entry point
//! takes and returns plain C types; [`AttractorPlayerOptions`] is the only
//! struct, and it is passed by pointer.
//!
//! The matching header lives in `include/attractor.h`. It is maintained by
//! hand; `tests/header.rs` fails when the declarations and the exported
//! symbols drift apart.
//!
//! # Safety
//!
//! Every function that takes a pointer is `unsafe`: the pointers must be
//! valid for their documented use, and a player may only be used from one
//! thread at a time. A destroyed player pointer must not be used again.

use std::error::Error;
use std::ffi::{CStr, CString, c_char, c_void};
use std::fmt;
use std::path::Path;
use std::sync::OnceLock;

use attractor_core::catalog::{self, CatalogError};
use attractor_core::{RandomizerError, SplitMix64, TraceColorMode};
use attractor_gpu::{GpuContext, GpuError, SurfaceTarget};
use attractor_player::{Player, PlayerError, PlayerOptions, RestartOutcome, TickEvent};
use attractor_shell::seed::time_seed;
use attractor_shell::{SelectionError, Settings, selection};

pub mod android_support;

pub mod catalog_export;

/// The JNI entry points the Android wallpaper calls.
#[cfg(target_os = "android")]
mod android;

/// The call succeeded.
pub const ATTRACTOR_PLAYER_OK: i32 = 0;
/// A degenerate run was replaced with a fresh selection.
pub const ATTRACTOR_PLAYER_RESTARTED: i32 = 1;
/// The restart limiter blocks a restart; retry after the reported delay.
pub const ATTRACTOR_PLAYER_RESTART_DEFERRED: i32 = 2;
/// The health monitor rejected the run (only without automatic healing).
pub const ATTRACTOR_PLAYER_UNHEALTHY: i32 = 3;
/// The call failed; `attractor_player_last_error` explains why.
pub const ATTRACTOR_PLAYER_ERROR: i32 = 4;
/// A null or otherwise unusable argument was passed.
pub const ATTRACTOR_PLAYER_INVALID_ARGUMENT: i32 = -1;

/// Construction settings for one player.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttractorPlayerOptions {
    /// Seed for the attractor and the camera; zero picks a clock-based seed.
    pub seed: u64,
    /// Surface width in pixels.
    pub width: u32,
    /// Surface height in pixels.
    pub height: u32,
    /// Overlay font and margin multiplier (a Retina surface passes 2).
    pub overlay_scale: f32,
    /// Non-zero selects wgpu's `noop` backend, used by tests and CI only.
    pub use_noop_backend: u32,
}

/// The native configuration for one player.
///
/// Every string is UTF-8 and NUL-terminated; a null pointer or an empty
/// string means "not set". A string that is not UTF-8, or a colour mode that
/// is not one of [`TraceColorMode::as_str`]'s names, makes the whole model
/// fall back to the defaults, exactly like an unreadable settings file.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttractorPlayerSettings {
    /// Attractor id to pin; null or empty draws a random one.
    pub attractor: *const c_char,
    /// Ids the random draw may choose; null or zero length means the whole
    /// catalog.
    pub pool: *const *const c_char,
    /// Number of entries in `pool`.
    pub pool_len: usize,
    /// Colour-mode name; null or empty keeps the attractor's own mode.
    pub color_mode: *const c_char,
    /// Non-zero draws the formula overlay.
    pub show_overlay: u32,
}

/// Map the C settings structure onto the shared model.
fn map_settings(settings: &AttractorPlayerSettings) -> Result<Settings, &'static str> {
    fn read(pointer: *const c_char) -> Result<Option<String>, &'static str> {
        if pointer.is_null() {
            return Ok(None);
        }
        let text = unsafe { CStr::from_ptr(pointer) }
            .to_str()
            .map_err(|_| "a string is not UTF-8")?;
        Ok(Some(text.to_owned()))
    }

    let pin = read(settings.attractor)?
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    let color_mode = match read(settings.color_mode)? {
        None => None,
        Some(name) => {
            let name = name.trim();
            if name.is_empty() {
                None
            } else {
                Some(TraceColorMode::from_name(name).ok_or("the colour mode is unknown")?)
            }
        }
    };
    let mut pool = Vec::new();
    if settings.pool_len > 0 {
        if settings.pool.is_null() {
            return Err("the pool is null but its length is not zero");
        }
        for pointer in unsafe { std::slice::from_raw_parts(settings.pool, settings.pool_len) } {
            if let Some(id) = read(*pointer)? {
                pool.push(id);
            }
        }
    }
    Ok(Settings {
        attractor: pin,
        attractors: pool,
        color_mode,
        show_overlay: settings.show_overlay != 0,
    })
}

/// Map the C settings structure onto the shared model, defaulting on any
/// problem.
///
/// # Safety
///
/// `settings` and every pointer it carries must be null or valid for their
/// documented use.
unsafe fn settings_from_c(settings: *const AttractorPlayerSettings) -> Settings {
    let Some(settings) = (unsafe { settings.as_ref() }) else {
        return Settings::default();
    };
    match map_settings(settings) {
        Ok(settings) => settings,
        Err(reason) => {
            log::warn!("the native settings are unreadable ({reason}); using the defaults");
            Settings::default()
        }
    }
}

/// The export built once for [`attractor_catalog_json`].
static CATALOG_JSON: OnceLock<Option<CString>> = OnceLock::new();

/// The runnable catalog as process-lifetime NUL-terminated JSON:
/// `[{"id","name"}, …]` in catalog order, or null when it cannot be built.
///
/// The pointer stays valid for the process lifetime, so a host parses it once
/// and does not free it.
#[unsafe(no_mangle)]
pub extern "C" fn attractor_catalog_json() -> *const c_char {
    CATALOG_JSON
        .get_or_init(|| match catalog_export::catalog_json() {
            Ok(json) => CString::new(json).ok(),
            Err(error) => {
                log::warn!("cannot export the catalog: {error}");
                None
            }
        })
        .as_ref()
        .map_or(std::ptr::null(), |json| json.as_ptr())
}

/// The opaque player handle.
///
/// Fields drop in declaration order, so the surface and the player (which
/// owns GPU resources) are released before the context that created them.
pub struct AttractorPlayer {
    surface: Option<SurfaceTarget>,
    player: Player,
    context: GpuContext,
    last_error: Option<CString>,
}

impl AttractorPlayer {
    fn clear_error(&mut self) {
        self.last_error = None;
    }

    fn set_error(&mut self, message: impl fmt::Display) {
        self.last_error = CString::new(message.to_string()).ok();
    }
}

/// Create a player from the bundled catalog and the platform's settings
/// store: the settings file on Windows and Linux, the plain defaults on
/// macOS, whose host passes [`attractor_player_create_with_settings`] instead.
///
/// Returns null when the options are null, the GPU context cannot be created
/// or the catalog has no runnable descriptor. Failures are logged through the
/// `log` crate; there is no handle to carry a message when creation fails.
///
/// # Safety
///
/// `options` must point to a readable [`AttractorPlayerOptions`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attractor_player_create(
    options: *const AttractorPlayerOptions,
) -> *mut AttractorPlayer {
    let Some(options) = (unsafe { options.as_ref() }) else {
        return std::ptr::null_mut();
    };
    let settings = load_settings(Settings::environment_path().as_deref());
    match create_player(options, &settings) {
        Ok(player) => Box::into_raw(Box::new(player)),
        Err(error) => {
            log::error!("cannot create the attractor player: {error}");
            std::ptr::null_mut()
        }
    }
}

/// Create a player from an explicit native settings model.
///
/// A null `settings` means the plain defaults and consults no store, so the
/// player is fully determined by its arguments. This is the entry point the
/// macOS host uses with the values it read from `ScreenSaverDefaults`.
///
/// Returns null under the same conditions as
/// [`attractor_player_create`].
///
/// # Safety
///
/// `options` must point to a readable [`AttractorPlayerOptions`]; `settings`
/// must be null or point to a readable [`AttractorPlayerSettings`] whose
/// pointers are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attractor_player_create_with_settings(
    options: *const AttractorPlayerOptions,
    settings: *const AttractorPlayerSettings,
) -> *mut AttractorPlayer {
    let Some(options) = (unsafe { options.as_ref() }) else {
        return std::ptr::null_mut();
    };
    let settings = unsafe { settings_from_c(settings) };
    match create_player(options, &settings) {
        Ok(player) => Box::into_raw(Box::new(player)),
        Err(error) => {
            log::error!("cannot create the attractor player: {error}");
            std::ptr::null_mut()
        }
    }
}

/// Destroy a player and release its GPU resources. Accepts null.
///
/// # Safety
///
/// `player` must come from [`attractor_player_create`] and must not be used
/// afterwards. Destroying it twice is undefined behaviour.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attractor_player_destroy(player: *mut AttractorPlayer) {
    if !player.is_null() {
        drop(unsafe { Box::from_raw(player) });
    }
}

/// Advance one frame by `dt` seconds of wall-clock time.
///
/// When the restart limiter blocks a deferred restart,
/// `retry_after_seconds` (when not null) receives how long to wait before the
/// next attempt. The status is one of the `ATTRACTOR_PLAYER_*` constants.
///
/// # Safety
///
/// `player` must be a live handle; `retry_after_seconds` must be null or
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attractor_player_tick(
    player: *mut AttractorPlayer,
    dt: f64,
    retry_after_seconds: *mut f64,
) -> i32 {
    let Some(player) = (unsafe { player.as_mut() }) else {
        return ATTRACTOR_PLAYER_INVALID_ARGUMENT;
    };
    match player.player.tick(dt) {
        Ok(TickEvent::Advanced) => {
            player.clear_error();
            ATTRACTOR_PLAYER_OK
        }
        Ok(TickEvent::Restarted) => {
            player.clear_error();
            ATTRACTOR_PLAYER_RESTARTED
        }
        Ok(TickEvent::RestartDeferred {
            retry_after_seconds: retry,
        }) => {
            if let Some(out) = unsafe { retry_after_seconds.as_mut() } {
                *out = retry;
            }
            player.clear_error();
            ATTRACTOR_PLAYER_RESTART_DEFERRED
        }
        Err(PlayerError::Unhealthy(issue)) => {
            player.set_error(format!("simulation health check failed: {issue:?}"));
            ATTRACTOR_PLAYER_UNHEALTHY
        }
        Err(error) => {
            player.set_error(error);
            ATTRACTOR_PLAYER_ERROR
        }
    }
}

/// Render the current frame into `pixels` as tightly packed RGBA8 rows.
///
/// `pixels_len` must be at least `width * height * 4` bytes, where the width
/// and height come from [`attractor_player_width`] and
/// [`attractor_player_height`]. The buffer is fully overwritten on success.
///
/// # Safety
///
/// `player` must be a live handle; `pixels` must be writable for
/// `pixels_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attractor_player_render(
    player: *mut AttractorPlayer,
    pixels: *mut u8,
    pixels_len: usize,
) -> i32 {
    let Some(player) = (unsafe { player.as_mut() }) else {
        return ATTRACTOR_PLAYER_INVALID_ARGUMENT;
    };
    let (width, height) = player.player.size();
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4));
    let Some(expected) = expected else {
        player.set_error(format!(
            "the frame size {width}x{height} does not fit a buffer"
        ));
        return ATTRACTOR_PLAYER_INVALID_ARGUMENT;
    };
    if pixels.is_null() || pixels_len < expected {
        player.set_error(format!(
            "the pixel buffer holds {pixels_len} bytes, {expected} are required"
        ));
        return ATTRACTOR_PLAYER_INVALID_ARGUMENT;
    }
    match player.player.render(&player.context) {
        Ok(frame) => {
            debug_assert_eq!(frame.len(), expected);
            unsafe { std::ptr::copy_nonoverlapping(frame.as_ptr(), pixels, expected) };
            player.clear_error();
            ATTRACTOR_PLAYER_OK
        }
        Err(error) => {
            player.set_error(error);
            ATTRACTOR_PLAYER_ERROR
        }
    }
}

/// Attach a native presentation layer to the player.
///
/// On macOS `layer` is a `CAMetalLayer *` owned by the host view; the layer
/// must outlive the player. Once attached, [`attractor_player_draw`] presents
/// frames instead of reading them back. The Windows, Linux and Android shells
/// build their own surfaces inside their crates, so this C entry point is
/// Apple-only and reports [`ATTRACTOR_PLAYER_ERROR`] elsewhere.
///
/// # Safety
///
/// `player` must be a live handle and `layer` must be a valid `CAMetalLayer`
/// that outlives the player.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attractor_player_attach_layer(
    player: *mut AttractorPlayer,
    layer: *mut c_void,
) -> i32 {
    let Some(player) = (unsafe { player.as_mut() }) else {
        return ATTRACTOR_PLAYER_INVALID_ARGUMENT;
    };
    if layer.is_null() {
        player.set_error("the presentation layer is null");
        return ATTRACTOR_PLAYER_INVALID_ARGUMENT;
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        let (width, height) = player.player.size();
        // SAFETY: the caller guarantees the layer outlives the player.
        match unsafe { SurfaceTarget::from_metal_layer(&player.context, layer, width, height) } {
            Ok(surface) => {
                player.surface = Some(surface);
                player.clear_error();
                ATTRACTOR_PLAYER_OK
            }
            Err(error) => {
                player.set_error(error);
                ATTRACTOR_PLAYER_ERROR
            }
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        player.set_error("native presentation layers are not supported on this platform");
        ATTRACTOR_PLAYER_ERROR
    }
}

/// Draw the current frame into the attached layer and present it.
///
/// Returns [`ATTRACTOR_PLAYER_ERROR`] when no layer was attached; the surface
/// may skip a frame (a timeout or an occluded layer) and still report success.
///
/// # Safety
///
/// `player` must be a live handle with a layer attached.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attractor_player_draw(player: *mut AttractorPlayer) -> i32 {
    let Some(player) = (unsafe { player.as_mut() }) else {
        return ATTRACTOR_PLAYER_INVALID_ARGUMENT;
    };
    if player.surface.is_none() {
        player.set_error("no presentation layer is attached");
        return ATTRACTOR_PLAYER_ERROR;
    }
    let result = {
        let target = player
            .surface
            .as_mut()
            .expect("the surface presence was checked above");
        player.player.render_to_surface(&player.context, target)
    };
    match result {
        Ok(()) => {
            player.clear_error();
            ATTRACTOR_PLAYER_OK
        }
        Err(error) => {
            player.set_error(error);
            ATTRACTOR_PLAYER_ERROR
        }
    }
}

/// Retarget the player at a new surface size.
///
/// # Safety
///
/// `player` must be a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attractor_player_resize(
    player: *mut AttractorPlayer,
    width: u32,
    height: u32,
    overlay_scale: f32,
) -> i32 {
    let Some(player) = (unsafe { player.as_mut() }) else {
        return ATTRACTOR_PLAYER_INVALID_ARGUMENT;
    };
    if width == 0 || height == 0 {
        player.set_error(format!("invalid frame size {width}x{height}"));
        return ATTRACTOR_PLAYER_INVALID_ARGUMENT;
    }
    match player.player.resize(width, height, overlay_scale) {
        Ok(()) => {
            player.clear_error();
            ATTRACTOR_PLAYER_OK
        }
        Err(error) => {
            player.set_error(error);
            ATTRACTOR_PLAYER_ERROR
        }
    }
}

/// Replace the current run with a fresh random selection.
///
/// Returns `ATTRACTOR_PLAYER_RESTARTED`, or `ATTRACTOR_PLAYER_RESTART_DEFERRED`
/// when the restart limiter blocks it (the next [`attractor_player_tick`]
/// retries automatically).
///
/// # Safety
///
/// `player` must be a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attractor_player_restart(player: *mut AttractorPlayer) -> i32 {
    let Some(player) = (unsafe { player.as_mut() }) else {
        return ATTRACTOR_PLAYER_INVALID_ARGUMENT;
    };
    match player.player.restart() {
        Ok(RestartOutcome::Restarted) => {
            player.clear_error();
            ATTRACTOR_PLAYER_RESTARTED
        }
        Ok(RestartOutcome::Blocked { .. }) => {
            player.clear_error();
            ATTRACTOR_PLAYER_RESTART_DEFERRED
        }
        Err(error) => {
            player.set_error(error);
            ATTRACTOR_PLAYER_ERROR
        }
    }
}

/// Current surface width in pixels, or zero for a null handle.
///
/// # Safety
///
/// `player` must be null or a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attractor_player_width(player: *const AttractorPlayer) -> u32 {
    unsafe { player.as_ref() }
        .map(|player| player.player.size().0)
        .unwrap_or(0)
}

/// Current surface height in pixels, or zero for a null handle.
///
/// # Safety
///
/// `player` must be null or a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attractor_player_height(player: *const AttractorPlayer) -> u32 {
    unsafe { player.as_ref() }
        .map(|player| player.player.size().1)
        .unwrap_or(0)
}

/// The last failure message, or null when the last call succeeded.
///
/// The pointer stays valid until the next call that touches the player and is
/// owned by the player; do not free it. The string is UTF-8 and
/// NUL-terminated.
///
/// # Safety
///
/// `player` must be null or a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attractor_player_last_error(
    player: *const AttractorPlayer,
) -> *const c_char {
    unsafe { player.as_ref() }
        .and_then(|player| player.last_error.as_ref())
        .map_or(std::ptr::null(), |error| error.as_ptr())
}

/// A failure while creating a player.
#[derive(Debug)]
enum CreateError {
    Catalog(CatalogError),
    EmptyCatalog,
    Selection(SelectionError),
    Player(PlayerError),
}

impl fmt::Display for CreateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Catalog(error) => write!(formatter, "failed to load the catalog: {error}"),
            Self::EmptyCatalog => {
                write!(formatter, "the attractor catalog has no runnable entries")
            }
            Self::Selection(error) => write!(formatter, "cannot select an attractor: {error}"),
            Self::Player(error) => write!(formatter, "{error}"),
        }
    }
}

impl Error for CreateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Catalog(error) => Some(error),
            Self::EmptyCatalog => None,
            Self::Selection(error) => Some(error),
            Self::Player(error) => Some(error),
        }
    }
}

impl From<PlayerError> for CreateError {
    fn from(error: PlayerError) -> Self {
        Self::Player(error)
    }
}

impl From<GpuError> for CreateError {
    fn from(error: GpuError) -> Self {
        Self::Player(PlayerError::Gpu(error))
    }
}

impl From<RandomizerError> for CreateError {
    fn from(error: RandomizerError) -> Self {
        Self::Player(PlayerError::Randomizer(error))
    }
}

impl From<SelectionError> for CreateError {
    fn from(error: SelectionError) -> Self {
        Self::Selection(error)
    }
}

/// Read the settings file, falling back to defaults on any problem.
///
/// A missing, unreadable or corrupt file never blocks the saver; the log
/// carries the path that was tried, which is what the macOS feasibility
/// check reads.
fn load_settings(path: Option<&Path>) -> Settings {
    let Some(path) = path else {
        return Settings::default();
    };
    match Settings::load(path) {
        Ok(settings) => {
            log::info!("settings loaded from {}", path.display());
            settings
        }
        Err(error) => {
            log::warn!("cannot read {}: {error}", path.display());
            Settings::default()
        }
    }
}

fn create_player(
    options: &AttractorPlayerOptions,
    settings: &Settings,
) -> Result<AttractorPlayer, CreateError> {
    let context = if options.use_noop_backend != 0 {
        GpuContext::new_noop()?
    } else {
        GpuContext::new()?
    };

    let validation = catalog::bundled_validation().map_err(CreateError::Catalog)?;
    for issue in &validation.issues {
        log::warn!(
            "dropping attractor '{}' ({}): {}",
            issue.descriptor_id,
            issue.field,
            issue.message
        );
    }
    let descriptors = validation.valid;
    if descriptors.is_empty() {
        return Err(CreateError::EmptyCatalog);
    }

    let seed = if options.seed == 0 {
        time_seed()
    } else {
        options.seed
    };
    let mut rng = SplitMix64::new(seed);
    let selection = selection::choose(settings, &descriptors, &mut rng)?;
    let restart_catalog = settings.resolve_pool(&descriptors);

    let player = Player::new(
        selection,
        restart_catalog,
        PlayerOptions {
            heal_automatically: true,
            width: options.width,
            height: options.height,
            overlay_scale: options.overlay_scale,
            show_overlay: settings.show_overlay,
            color_mode: settings.color_mode,
            ..PlayerOptions::default()
        },
        rng,
    )?;

    Ok(AttractorPlayer {
        surface: None,
        player,
        context,
        last_error: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;
    use std::path::PathBuf;

    fn temporary_path() -> PathBuf {
        let unique = format!(
            "attractor-ffi-settings-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock is after the epoch")
                .as_nanos()
        );
        std::env::temp_dir().join(unique).join("settings.json")
    }

    #[test]
    fn a_missing_path_loads_the_defaults() {
        assert_eq!(load_settings(None), Settings::default());
        assert_eq!(load_settings(Some(&temporary_path())), Settings::default());
    }

    #[test]
    fn a_file_loads_its_pin_pool_mode_and_overlay() {
        let path = temporary_path();
        std::fs::create_dir_all(path.parent().expect("the path has a parent"))
            .expect("creates the directory");
        std::fs::write(
            &path,
            r#"{"attractor":"lorenz","attractors":["lorenz"],"color_mode":"depth","show_overlay":false}"#,
        )
        .expect("writes the file");
        let settings = load_settings(Some(&path));
        assert_eq!(settings.attractor.as_deref(), Some("lorenz"));
        assert_eq!(settings.attractors, ["lorenz"]);
        assert_eq!(
            settings.color_mode,
            Some(attractor_core::TraceColorMode::Depth)
        );
        assert!(!settings.show_overlay);
        std::fs::remove_dir_all(path.parent().expect("the path has a parent"))
            .expect("removes the directory");
    }

    #[test]
    fn a_corrupt_file_loads_the_defaults() {
        let path = temporary_path();
        std::fs::create_dir_all(path.parent().expect("the path has a parent"))
            .expect("creates the directory");
        std::fs::write(&path, "{not json}").expect("writes the file");
        assert_eq!(load_settings(Some(&path)), Settings::default());
        std::fs::remove_dir_all(path.parent().expect("the path has a parent"))
            .expect("removes the directory");
    }

    fn c_settings(
        pin: Option<&CStr>,
        pool: &[&CStr],
        mode: Option<&CStr>,
        overlay: bool,
    ) -> (AttractorPlayerSettings, Vec<*const c_char>) {
        let pool_pointers: Vec<*const c_char> = pool.iter().map(|id| id.as_ptr()).collect();
        let settings = AttractorPlayerSettings {
            attractor: pin.map_or(std::ptr::null(), CStr::as_ptr),
            pool: pool_pointers.as_ptr(),
            pool_len: pool_pointers.len(),
            color_mode: mode.map_or(std::ptr::null(), CStr::as_ptr),
            show_overlay: u32::from(overlay),
        };
        (settings, pool_pointers)
    }

    #[test]
    fn a_null_settings_pointer_is_the_default_model() {
        assert_eq!(
            unsafe { settings_from_c(std::ptr::null()) },
            Settings::default()
        );
    }

    #[test]
    fn the_c_struct_maps_to_the_settings_model() {
        let pin = c"lorenz";
        let pool = [c"lorenz", c" hadley "];
        let mode = c"age";
        let (settings, _keep) = c_settings(Some(pin), &pool, Some(mode), false);
        let mapped = unsafe { settings_from_c(&settings) };
        assert_eq!(mapped.attractor.as_deref(), Some("lorenz"));
        assert_eq!(mapped.attractors, ["lorenz", " hadley "]);
        assert_eq!(mapped.color_mode, Some(attractor_core::TraceColorMode::Age));
        assert!(!mapped.show_overlay);
    }

    #[test]
    fn a_blank_pin_is_no_pin() {
        let (settings, _keep) = c_settings(Some(c"   "), &[], None, true);
        assert_eq!(unsafe { settings_from_c(&settings) }.attractor, None);
    }

    #[test]
    fn an_unknown_colour_mode_makes_the_whole_store_unreadable() {
        let (settings, _keep) = c_settings(Some(c"lorenz"), &[], Some(c"rainbow"), true);
        assert_eq!(unsafe { settings_from_c(&settings) }, Settings::default());
    }

    #[test]
    fn a_non_utf8_string_falls_back_to_defaults() {
        let bytes = [0xFFu8, 0x00];
        let bad = unsafe { CStr::from_bytes_with_nul_unchecked(&bytes) };
        let (settings, _keep) = c_settings(Some(bad), &[], None, true);
        assert_eq!(unsafe { settings_from_c(&settings) }, Settings::default());
    }

    #[test]
    fn the_catalog_export_is_valid_json() {
        let pointer = attractor_catalog_json();
        assert!(!pointer.is_null());
        let json = unsafe { std::ffi::CStr::from_ptr(pointer) }
            .to_str()
            .expect("the export is UTF-8");
        assert!(serde_json::from_str::<serde_json::Value>(json).is_ok());
    }
}
