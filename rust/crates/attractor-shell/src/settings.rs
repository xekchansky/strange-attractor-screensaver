//! The settings file every shell reads.
//!
//! Windows keeps it under `%APPDATA%\StrangeAttractor\settings.json`, macOS
//! under `~/Library/Application Support/StrangeAttractor/settings.json`, and
//! Linux follows the XDG base directory spec and keeps it under
//! `$XDG_CONFIG_HOME/strange-attractor/settings.json` (usually
//! `~/.config/strange-attractor/settings.json`). The file stores the pinned
//! attractor, the random pool, the colour mode and the overlay toggle; it is
//! plain JSON with unknown keys ignored and an absent key meaning the
//! default, so a later build may add fields without breaking an older one.

use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use attractor_core::{AttractorDescriptor, TraceColorMode};
use serde::{Deserialize, Serialize};

/// Directory under the platform's configuration root that holds the file.
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub const DIRECTORY_NAME: &str = "StrangeAttractor";
/// Directory under the platform's configuration root that holds the file.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub const DIRECTORY_NAME: &str = "strange-attractor";
/// Name of the settings file inside [`DIRECTORY_NAME`].
pub const FILE_NAME: &str = "settings.json";

/// Everything the user can choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Attractor id to pin; `None` (or an unknown id) draws a random one on
    /// every launch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attractor: Option<String>,
    /// Attractors the random draw may choose; empty means the whole catalog.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attractors: Vec<String>,
    /// Colour mode override; `None` keeps the mode sampled with the
    /// attractor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_mode: Option<TraceColorMode>,
    /// Draw the formula overlay; `true` unless the user turns it off.
    #[serde(skip_serializing_if = "is_true")]
    pub show_overlay: bool,
}

/// Serde predicate that omits the default-on overlay flag.
fn is_true(value: &bool) -> bool {
    *value
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            attractor: None,
            attractors: Vec::new(),
            color_mode: None,
            show_overlay: true,
        }
    }
}

impl Settings {
    /// Path of the settings file under `config_root`.
    ///
    /// `None` means the environment did not provide a configuration
    /// directory, so the saver runs with defaults and a settings window, if
    /// the platform has one, reports the problem.
    pub fn path_in(config_root: Option<&Path>) -> Option<PathBuf> {
        config_root.map(|root| root.join(DIRECTORY_NAME).join(FILE_NAME))
    }

    /// Path of the settings file for the current user.
    pub fn environment_path() -> Option<PathBuf> {
        Self::path_in(Self::environment_config_root().as_deref())
    }

    /// The platform's configuration root from the environment.
    fn environment_config_root() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            std::env::var_os("APPDATA").map(PathBuf::from)
        }
        #[cfg(target_os = "linux")]
        {
            let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
            let home = std::env::var_os("HOME").map(PathBuf::from);
            Self::config_root(xdg.as_deref(), home.as_deref())
        }
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var_os("HOME").map(PathBuf::from);
            Self::apple_config_root(home.as_deref())
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        {
            None
        }
    }

    /// The macOS configuration root: `~/Library/Application Support`.
    ///
    /// Splitting the environment lookup from the rule keeps it testable on
    /// every development OS, like [`Settings::config_root`].
    pub fn apple_config_root(home: Option<&Path>) -> Option<PathBuf> {
        home.map(|home| home.join("Library").join("Application Support"))
    }

    /// Resolve the configuration root the way the XDG spec does.
    ///
    /// `XDG_CONFIG_HOME` wins only when it is an absolute path; otherwise the
    /// fallback is `~/.config`. Splitting the environment lookup from the
    /// rule keeps the rule testable on every development OS.
    pub fn config_root(xdg_config_home: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
        if let Some(root) = xdg_config_home.filter(|root| root.is_absolute()) {
            return Some(root.to_path_buf());
        }
        home.map(|home| home.join(".config"))
    }

    /// Read the file, returning defaults when it does not exist yet.
    pub fn load(path: &Path) -> Result<Self, SettingsError> {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).map_err(SettingsError::Decode),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(SettingsError::Io(error)),
        }
    }

    /// Write the file, creating its directory when needed.
    ///
    /// The write goes to a sibling temporary file and is renamed into place,
    /// so an interrupted save cannot leave a half-written settings file.
    pub fn save(&self, path: &Path) -> Result<(), SettingsError> {
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory).map_err(SettingsError::Io)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(SettingsError::Encode)?;
        let temporary = path.with_extension("json.tmp");
        fs::write(&temporary, text).map_err(SettingsError::Io)?;
        fs::rename(&temporary, path).map_err(SettingsError::Io)
    }

    /// The pinned descriptor, when the id names one in the catalog.
    ///
    /// An empty or stale id is treated as "random", so uninstalling an
    /// attractor from the catalog does not break the saver.
    pub fn resolve<'a>(
        &self,
        catalog: &'a [AttractorDescriptor],
    ) -> Option<&'a AttractorDescriptor> {
        let id = self
            .attractor
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())?;
        catalog.iter().find(|descriptor| descriptor.id == id)
    }

    /// The descriptors a random draw may choose.
    ///
    /// The pool is a set of ids: whitespace is trimmed, empty and duplicate
    /// ids are ignored, and the result keeps catalog order so a seed
    /// reproduces the same run. An absent or empty pool, and a pool that
    /// names no catalog attractor, mean the whole catalog.
    pub fn resolve_pool(&self, catalog: &[AttractorDescriptor]) -> Vec<AttractorDescriptor> {
        let mut named: Vec<&str> = Vec::new();
        for id in &self.attractors {
            let id = id.trim();
            if !id.is_empty() && !named.contains(&id) {
                named.push(id);
            }
        }
        if named.is_empty() {
            return catalog.to_vec();
        }
        let pool: Vec<AttractorDescriptor> = catalog
            .iter()
            .filter(|descriptor| named.contains(&descriptor.id.as_str()))
            .cloned()
            .collect();
        if pool.is_empty() {
            log::warn!("the settings pool names no catalog attractor; using the whole catalog");
            return catalog.to_vec();
        }
        pool
    }
}

/// A settings file that could not be read, decoded or written.
#[derive(Debug)]
pub enum SettingsError {
    /// The file system rejected the operation.
    Io(io::Error),
    /// The file is not valid settings JSON.
    Decode(serde_json::Error),
    /// The settings could not be encoded.
    Encode(serde_json::Error),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "cannot access the settings file: {error}"),
            Self::Decode(error) => write!(formatter, "cannot decode the settings file: {error}"),
            Self::Encode(error) => write!(formatter, "cannot encode the settings: {error}"),
        }
    }
}

impl Error for SettingsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Decode(error) | Self::Encode(error) => Some(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use attractor_core::TraceColorMode;

    use super::*;

    /// A unique empty directory under the system temporary directory.
    ///
    /// The crate has no `tempfile` dependency, and the tests only need a path
    /// that no other test uses.
    fn temporary_directory() -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = format!(
            "attractor-settings-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        std::env::temp_dir().join(unique)
    }

    fn descriptor(id: &str) -> AttractorDescriptor {
        let mut descriptor = attractor_core::catalog::bundled()
            .expect("the bundled catalog decodes")
            .into_iter()
            .next()
            .expect("the catalog is not empty");
        descriptor.id = id.to_owned();
        descriptor
    }

    #[test]
    fn the_path_lives_under_the_configuration_directory() {
        let path = Settings::path_in(Some(Path::new("config-root"))).expect("the path is derived");
        assert!(path.ends_with(Path::new(DIRECTORY_NAME).join(FILE_NAME)));
        assert_eq!(Settings::path_in(None), None);
    }

    #[test]
    fn an_absolute_xdg_config_home_wins() {
        let root = Settings::config_root(
            Some(Path::new("/home/me/.config-custom")),
            Some(Path::new("/home/me")),
        );
        assert_eq!(root, Some(PathBuf::from("/home/me/.config-custom")));
    }

    #[test]
    fn a_relative_xdg_config_home_is_ignored() {
        let root = Settings::config_root(
            Some(Path::new("relative/config")),
            Some(Path::new("/home/me")),
        );
        assert_eq!(root, Some(PathBuf::from("/home/me/.config")));
    }

    #[test]
    fn the_home_directory_is_the_fallback() {
        assert_eq!(
            Settings::config_root(None, Some(Path::new("/home/me"))),
            Some(PathBuf::from("/home/me/.config"))
        );
        assert_eq!(Settings::config_root(None, None), None);
    }

    #[test]
    fn a_missing_file_loads_the_defaults() {
        let path = temporary_directory().join(FILE_NAME);
        assert_eq!(
            Settings::load(&path).expect("missing is not an error"),
            Settings::default()
        );
    }

    #[test]
    fn saving_and_loading_round_trips() {
        let directory = temporary_directory();
        let path = directory.join(FILE_NAME);
        let settings = Settings {
            attractor: Some("lorenz".to_owned()),
            ..Settings::default()
        };
        settings.save(&path).expect("the settings are written");
        assert_eq!(
            Settings::load(&path).expect("the settings are read"),
            settings
        );
        fs::remove_dir_all(directory).expect("the temporary directory is removed");
    }

    #[test]
    fn a_random_choice_writes_an_empty_object() {
        let directory = temporary_directory();
        let path = directory.join(FILE_NAME);
        Settings::default()
            .save(&path)
            .expect("the settings are written");
        let text = fs::read_to_string(&path).expect("the file exists");
        assert_eq!(text.trim(), "{}");
        fs::remove_dir_all(directory).expect("the temporary directory is removed");
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let settings: Settings =
            serde_json::from_str(r#"{"attractor":"aizawa","speed":2}"#).expect("the JSON decodes");
        assert_eq!(settings.attractor.as_deref(), Some("aizawa"));
    }

    #[test]
    fn a_corrupt_file_is_an_error() {
        let directory = temporary_directory();
        fs::create_dir_all(&directory).expect("the directory is created");
        let path = directory.join(FILE_NAME);
        fs::write(&path, "{not json}").expect("the file is written");
        assert!(matches!(
            Settings::load(&path),
            Err(SettingsError::Decode(_))
        ));
        fs::remove_dir_all(directory).expect("the temporary directory is removed");
    }

    #[test]
    fn default_settings_write_an_empty_object_and_show_the_overlay() {
        let settings = Settings::default();
        assert!(settings.show_overlay);
        assert!(settings.attractors.is_empty());
        assert_eq!(settings.color_mode, None);
        assert_eq!(serde_json::to_string(&settings).expect("encodes"), "{}");
    }

    #[test]
    fn the_new_keys_round_trip() {
        let text = r#"{
            "attractors": ["lorenz", "aizawa"],
            "color_mode": "age",
            "show_overlay": false
        }"#;
        let settings: Settings = serde_json::from_str(text).expect("decodes");
        assert_eq!(settings.attractors, ["lorenz", "aizawa"]);
        assert_eq!(settings.color_mode, Some(TraceColorMode::Age));
        assert!(!settings.show_overlay);
        let encoded = serde_json::to_string(&settings).expect("encodes");
        let again: Settings = serde_json::from_str(&encoded).expect("round-trips");
        assert_eq!(again, settings);
    }

    #[test]
    fn an_unknown_colour_mode_is_a_decode_error() {
        assert!(serde_json::from_str::<Settings>(r#"{"color_mode":"rainbow"}"#).is_err());
    }

    #[test]
    fn the_macos_root_is_application_support() {
        let root = Settings::apple_config_root(Some(Path::new("/Users/me")));
        assert_eq!(
            root,
            Some(PathBuf::from("/Users/me/Library/Application Support"))
        );
        assert_eq!(Settings::apple_config_root(None), None);
        let path = Settings::path_in(root.as_deref()).expect("the path is derived");
        assert!(path.ends_with(Path::new(DIRECTORY_NAME).join(FILE_NAME)));
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[test]
    fn apple_and_windows_share_the_directory_name() {
        assert_eq!(DIRECTORY_NAME, "StrangeAttractor");
    }

    #[test]
    fn a_pool_selects_a_catalog_ordered_subset() {
        let catalog = vec![
            descriptor("lorenz"),
            descriptor("aizawa"),
            descriptor("hadley"),
        ];
        let settings = Settings {
            attractors: vec![
                " hadley ".to_owned(),
                "lorenz".to_owned(),
                "hadley".to_owned(),
                String::new(),
            ],
            ..Settings::default()
        };
        let pool = settings.resolve_pool(&catalog);
        let ids: Vec<&str> = pool
            .iter()
            .map(|descriptor| descriptor.id.as_str())
            .collect();
        assert_eq!(ids, ["lorenz", "hadley"]);
    }

    #[test]
    fn an_absent_or_empty_pool_is_the_whole_catalog() {
        let catalog = vec![descriptor("lorenz"), descriptor("aizawa")];
        assert_eq!(Settings::default().resolve_pool(&catalog), catalog);
        let empty = Settings {
            attractors: vec![String::new()],
            ..Settings::default()
        };
        assert_eq!(empty.resolve_pool(&catalog), catalog);
    }

    #[test]
    fn a_fully_stale_pool_falls_back_to_the_catalog() {
        let catalog = vec![descriptor("lorenz")];
        let stale = Settings {
            attractors: vec!["gone".to_owned()],
            ..Settings::default()
        };
        assert_eq!(stale.resolve_pool(&catalog), catalog);
    }

    #[test]
    fn a_pinned_id_resolves_only_when_it_is_in_the_catalog() {
        let catalog = vec![descriptor("lorenz"), descriptor("aizawa")];
        let pinned = Settings {
            attractor: Some(" lorenz ".to_owned()),
            ..Settings::default()
        };
        assert_eq!(
            pinned
                .resolve(&catalog)
                .map(|descriptor| descriptor.id.as_str()),
            Some("lorenz")
        );
        let stale = Settings {
            attractor: Some("thomas".to_owned()),
            ..Settings::default()
        };
        assert!(stale.resolve(&catalog).is_none());
        let empty = Settings {
            attractor: Some("   ".to_owned()),
            ..Settings::default()
        };
        assert!(empty.resolve(&catalog).is_none());
        assert!(Settings::default().resolve(&catalog).is_none());
    }
}
