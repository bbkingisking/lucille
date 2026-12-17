use crate::{Error, Settings};
use serde_json::{Map, Value};

type Values = Map<String, Value>;

pub(crate) struct Document<S> {
    pub defaults: S,
    values: Values,
    fields: Vec<crate::FieldInfo>,
}

fn mapping(text: &str) -> Result<Values, String> {
    if text
        .lines()
        .all(|l| l.trim().is_empty() || l.trim_start().starts_with('#'))
    {
        return Ok(Values::new());
    }
    // YAML 1.2 leaves on/off available for enum variants.
    let mut options = serde_saphyr::Options::default();
    options.strict_booleans = true;
    options.reject_unsupported_tags = true;
    let values: Values =
        serde_saphyr::from_str_with_options(text, options).map_err(|e| e.to_string())?;
    for (key, value) in &values {
        if value.is_array() || value.is_object() {
            return Err(format!("{key} must be a scalar"));
        }
    }
    Ok(values)
}

fn decode<S: Settings>(values: Values) -> Result<S, String> {
    let settings: S = serde_path_to_error::deserialize(Value::Object(values.clone()))
        .map_err(|e| e.to_string())?;
    settings.validate()?;
    // Catch ignored keys, implicit defaults and lossy serialization before
    // rewriting a user's file, even without serde(deny_unknown_fields).
    if serde_json::to_value(&settings).map_err(|e| e.to_string())? != Value::Object(values) {
        return Err("keys and values must round-trip through the settings type".into());
    }
    Ok(settings)
}

const HEADER: &str = "\
# Commented settings follow the defaults, including changes in future versions.
# Uncomment a setting to override it. Edits apply when the app returns to the
# foreground. Startup and in-app changes regenerate this file, including comments.
";

/// Keep enum names readable. Quote ambiguous strings and arbitrary paths with
/// JSON escaping, which is also valid single-line YAML.
pub(crate) fn scalar(value: &Value) -> Result<String, String> {
    match value {
        Value::Array(_) | Value::Object(_) => Err("expected a scalar setting".into()),
        Value::String(s)
            if !s.is_empty()
                && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                && !matches!(s.as_str(), "true" | "false" | "null") =>
        {
            Ok(s.clone())
        }
        _ => Ok(value.to_string()),
    }
}

impl<S: Settings> Document<S> {
    pub fn new() -> Result<Self, Error> {
        let defaults = S::default();
        let fields = S::fields()?;
        let Value::Object(values) =
            serde_json::to_value(&defaults).map_err(|e| Error::Schema(e.to_string()))?
        else {
            return Err(Error::Schema("expected a settings struct".into()));
        };
        for field in &fields {
            if !values.contains_key(field.key) {
                return Err(Error::Schema(format!(
                    "{} must serialize under its own name",
                    field.key
                )));
            }
        }
        if values.len() != fields.len()
            || decode::<S>(values.clone()).map_err(Error::Schema)? != defaults
        {
            return Err(Error::Schema(
                "defaults must round-trip without data loss".into(),
            ));
        }
        Ok(Self {
            defaults,
            values,
            fields,
        })
    }

    pub fn parse(&self, text: &str) -> Result<S, Error> {
        let changes = mapping(text).map_err(Error::Invalid)?;
        let mut values = self.values.clone();
        for (key, value) in changes {
            let slot = values
                .get_mut(&key)
                .ok_or_else(|| Error::Invalid(format!("unknown key {key}")))?;
            *slot = value;
        }
        decode(values).map_err(Error::Invalid)
    }

    pub fn reference(&self) -> Result<String, Error> {
        self.format(&self.defaults, false)
    }

    pub fn render(&self, settings: &S) -> Result<String, Error> {
        self.format(settings, true)
    }

    fn format(&self, settings: &S, user_file: bool) -> Result<String, Error> {
        settings.validate().map_err(Error::Invalid)?;
        let values = serde_json::to_value(settings).map_err(|e| Error::Invalid(e.to_string()))?;
        let mut text = if user_file {
            HEADER.to_owned()
        } else {
            String::new()
        };
        for field in &self.fields {
            if !text.is_empty() {
                text.push('\n');
            }
            for line in &field.comments {
                text.push('#');
                if !line.is_empty() {
                    text.push(' ');
                    text.push_str(line);
                }
                text.push('\n');
            }
            let key = field.key;
            let value = values
                .get(key)
                .ok_or_else(|| Error::Invalid(format!("missing key {key}")))?;
            if user_file && value == &self.values[key] {
                text.push_str("# ");
            }
            text.push_str(key);
            text.push_str(": ");
            text.push_str(&scalar(value).map_err(Error::Invalid)?);
            text.push('\n');
        }
        if &self.parse(&text)? != settings {
            return Err(Error::Invalid(
                "change cannot be stored without data loss".into(),
            ));
        }
        Ok(text)
    }
}
