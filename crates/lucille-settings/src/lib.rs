//! Local, user-editable preferences. A setting is a typed value that round-trips
//! through the documented YAML file. Live application state belongs elsewhere.
//!
//! Use one plain struct with required fields, including for deserialization.
//! Supported values are booleans, numbers, strings, unit enums and optional
//! scalars (including UTF-8 paths). Use true/false for booleans. YAML 1.2
//! treats on/off as strings, so those spellings can name enum variants.
//! Omitted keys inherit the shipped defaults. Saving a value equal to its default
//! restores inheritance. The file is generated, so edits to comments are temporary.
//!
//! ```
//! use lucille_settings::{Settings, Store, field};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Clone, PartialEq, Serialize, Deserialize)]
//! struct AppSettings { font_size: u8 }
//!
//! impl Settings for AppSettings {
//!     const DEFAULTS: &str = "# Text size in pixels.\nfont_size: 14\n";
//!     fn validate(&self) -> Result<(), String> {
//!         if !(11..=20).contains(&self.font_size) {
//!             return Err("font_size must be between 11 and 20".into());
//!         }
//!         Ok(())
//!     }
//! }
//!
//! # let dir = tempfile::tempdir()?;
//! # let path = dir.path().join("settings.yaml");
//! let mut store = Store::<AppSettings>::open(path)?;
//! let size = field!(AppSettings, font_size);
//! store.update(|s| s.font_size += 1)?;
//! assert_eq!(*size.get(store.get()), 15);
//! store.reset_field(size)?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
mod document;
mod store;

use serde::{Serialize, de::DeserializeOwned};
pub use store::Store;

pub trait Settings: Serialize + DeserializeOwned + Clone + PartialEq + 'static {
    /// Complete flat YAML mapping. Put comments above their keys, with one
    /// scalar per line. Typically supplied with `include_str!`.
    const DEFAULTS: &'static str;
    /// Optional introductory comments for generated files.
    const HEADER: &'static str =
        "# Uncomment a setting to override its default. Saving regenerates this file.\n";

    fn validate(&self) -> Result<(), String> {
        Ok(())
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

/// Typed access to a struct member, shared by editing, dirty checks and reset.
pub struct Field<S, V> {
    get: fn(&S) -> &V,
    get_mut: fn(&mut S) -> &mut V,
}

impl<S, V> Copy for Field<S, V> {}
impl<S, V> Clone for Field<S, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S, V> Field<S, V> {
    pub const fn new(get: fn(&S) -> &V, get_mut: fn(&mut S) -> &mut V) -> Self {
        Self { get, get_mut }
    }

    pub fn get<'a>(self, settings: &'a S) -> &'a V {
        (self.get)(settings)
    }
    pub fn set(self, settings: &mut S, value: V) {
        *(self.get_mut)(settings) = value;
    }
}

#[macro_export]
macro_rules! field {
    ($settings:ty, $member:ident) => {
        $crate::Field::new(
            |s: &$settings| &s.$member,
            |s: &mut $settings| &mut s.$member,
        )
    };
}
