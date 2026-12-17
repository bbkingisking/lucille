use crate::{Error, document::scalar};
use serde::Serialize;

pub struct Choice<V> {
    pub value: V,
    pub label: &'static str,
    pub description: &'static str,
}

/// Derived on unit enums. Serde determines the spelling on disk, independently
/// of the button label.
pub trait SettingChoice: Serialize + Copy + PartialEq + 'static {
    const CHOICES: &'static [Choice<Self>];
}

pub trait SettingValue: Serialize + Sized + 'static {
    fn choices() -> &'static [Choice<Self>] {
        &[]
    }
}

impl<V: SettingChoice> SettingValue for V {
    fn choices() -> &'static [Choice<Self>] {
        V::CHOICES
    }
}

macro_rules! scalars {
    ($($ty:ty),*) => { $(impl SettingValue for $ty {})* };
}
scalars!(
    bool,
    String,
    std::path::PathBuf,
    u8,
    u16,
    u32,
    u64,
    usize,
    i8,
    i16,
    i32,
    i64,
    isize,
    f32,
    f64
);
impl<T: SettingValue> SettingValue for Option<T> {}

pub struct FieldInfo {
    pub(crate) key: &'static str,
    pub(crate) comments: Vec<String>,
}

/// Typed accessors and metadata generated for each preference.
pub struct Field<S, V> {
    pub key: &'static str,
    pub description: &'static str,
    pub bounds: Option<(V, V)>,
    get: fn(&S) -> &V,
    get_mut: fn(&mut S) -> &mut V,
}

impl<S, V: Copy> Copy for Field<S, V> {}
impl<S, V: Clone> Clone for Field<S, V> {
    fn clone(&self) -> Self {
        Self::new(
            self.key,
            self.description,
            self.bounds.clone(),
            self.get,
            self.get_mut,
        )
    }
}

impl<S, V> Field<S, V> {
    #[doc(hidden)]
    pub const fn new(
        key: &'static str,
        description: &'static str,
        bounds: Option<(V, V)>,
        get: fn(&S) -> &V,
        get_mut: fn(&mut S) -> &mut V,
    ) -> Self {
        Self {
            key,
            description,
            bounds,
            get,
            get_mut,
        }
    }
    pub fn get<'a>(&self, settings: &'a S) -> &'a V {
        (self.get)(settings)
    }
    pub fn set(&self, settings: &mut S, value: V) {
        *(self.get_mut)(settings) = value;
    }

    #[doc(hidden)]
    pub fn validate_range(&self, settings: &S) -> Result<(), String>
    where
        V: PartialOrd + std::fmt::Display,
    {
        if let Some((min, max)) = &self.bounds
            && !(min..=max).contains(&self.get(settings))
        {
            return Err(format!("{} must be between {min} and {max}", self.key));
        }
        Ok(())
    }

    #[doc(hidden)]
    pub fn info(&self) -> Result<FieldInfo, Error>
    where
        V: SettingValue,
    {
        let literal = |value: &V| {
            let value = serde_json::to_value(value).map_err(|e| Error::Schema(e.to_string()))?;
            scalar(&value).map_err(Error::Schema)
        };
        let mut comments = self
            .description
            .lines()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if let Some((min, max)) = &self.bounds {
            comments.push(format!("Range: {}–{}", literal(min)?, literal(max)?));
        }
        for choice in V::choices() {
            let value = literal(&choice.value)?;
            let mut lines = choice.description.lines();
            comments.push(format!(
                "  {value}: {}",
                lines.next().unwrap_or(choice.label)
            ));
            comments.extend(lines.map(|line| format!("    {line}")));
        }
        Ok(FieldInfo {
            key: self.key,
            comments,
        })
    }
}
