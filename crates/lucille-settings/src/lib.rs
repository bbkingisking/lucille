//! Declare local preferences once. Field order, doc comments, defaults and
//! ranges drive both the settings file and the optional GPUI controls.
//!
//! ```
//! use lucille_settings::{Settings, Store};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Clone, PartialEq, Serialize, Deserialize, Settings)]
//! struct Preferences {
//!     /// Text size in pixels.
//!     #[setting(default = 14, range = 11..=20)]
//!     size: u8,
//! }
//!
//! let reference = Preferences::defaults_yaml()?;
//! assert!(reference.contains("size: 14"));
//! # let dir = tempfile::tempdir()?;
//! let mut store = Store::<Preferences>::open(dir.path().join("settings.yaml"))?;
//! store.update(|s| s.size += 1)?;
//! store.reset_field(Preferences::SIZE)?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! Every field needs a default. Stored keys are the Rust field names.
//! ```compile_fail
//! #[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize, lucille_settings::Settings)]
//! struct Missing { size: u8 }
//! ```
mod document;
mod field;
mod store;

pub use field::{Choice, Field, FieldInfo, SettingChoice, SettingValue};
pub use lucille_settings_derive::{SettingChoice, Settings};
use serde::{Serialize, de::DeserializeOwned};
pub use store::Store;

pub trait Settings: Serialize + DeserializeOwned + Default + Clone + PartialEq + 'static {
    fn fields() -> Result<Vec<FieldInfo>, Error>;
    fn validate(&self) -> Result<(), String>;

    /// A deterministic, fully active reference file. Does not read user settings.
    fn defaults_yaml() -> Result<String, Error> {
        document::Document::<Self>::new()?.reference()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Invalid built-in settings: {0}")]
    Schema(String),
    #[error("Invalid settings: {0}")]
    Invalid(String),
    #[error("{path}: {source}")]
    File {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
}
