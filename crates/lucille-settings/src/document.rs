use crate::{Error, Settings};
use serde_json::{Map, Value};

type Values = Map<String, Value>;

pub(crate) struct Document<S> {
    pub defaults: S,
    values: Values,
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

fn entry(line: &str) -> Option<&str> {
    if line.trim().is_empty() || line.trim_start().starts_with('#') {
        return None;
    }
    Some(line.split_once(':').map_or(line, |(key, _)| key))
}

impl<S: Settings> Document<S> {
    pub fn new() -> Result<Self, Error> {
        if S::HEADER.lines().any(|line| entry(line).is_some()) {
            return Err(Error::Schema("header must contain only comments".into()));
        }
        let values = mapping(S::DEFAULTS).map_err(Error::Schema)?;
        let keys: Vec<_> = S::DEFAULTS.lines().filter_map(entry).collect();
        if keys.is_empty()
            || keys.len() != values.len()
            || keys.iter().any(|key| !values.contains_key(*key))
        {
            return Err(Error::Schema("expected one top-level key per line".into()));
        }
        let defaults = decode(values.clone()).map_err(Error::Schema)?;
        Ok(Self { defaults, values })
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

    pub fn render(&self, settings: &S) -> Result<String, Error> {
        settings.validate().map_err(Error::Invalid)?;
        let values = serde_json::to_value(settings).map_err(|e| Error::Invalid(e.to_string()))?;
        let mut text = S::HEADER.trim_end().to_string();
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        for line in S::DEFAULTS.lines() {
            if let Some(key) = entry(line) {
                let value = values
                    .get(key)
                    .ok_or_else(|| Error::Invalid(format!("missing key {key}")))?;
                if value != &self.values[key] {
                    text.push_str(key);
                    text.push_str(": ");
                    // JSON scalar literals are single-line YAML, including
                    // strings with embedded newlines, colons or comment marks.
                    text.push_str(&value.to_string());
                    text.push('\n');
                    continue;
                }
                text.push_str("# ");
            }
            text.push_str(line);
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
