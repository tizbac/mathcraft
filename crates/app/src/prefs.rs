//! Persistent app preferences stored through storytold's `craft-settings`.

use craft::settings::Settings;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub appearance: AppearancePrefs,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            appearance: AppearancePrefs::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AppearancePrefs {
    /// `light` or `dark`.
    pub mode: String,
    /// Built-in theme id, e.g. `craft.artcraft`.
    pub theme: String,
}

impl Default for AppearancePrefs {
    fn default() -> Self {
        AppearancePrefs {
            mode: "dark".to_string(),
            theme: "craft.artcraft".to_string(),
        }
    }
}

impl Settings for Prefs {
    const APP_ID: &'static str = "mathcraft";
    const SCHEMA_VERSION: u32 = 1;
}
