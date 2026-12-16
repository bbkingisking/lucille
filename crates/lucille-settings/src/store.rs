use crate::{Error, Field, Settings, document::Document};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// One application-wide store. The latest readable configuration stays active
/// until a valid external edit or a successful write replaces it.
pub struct Store<S> {
    path: PathBuf,
    document: Document<S>,
    current: S,
    problem: Option<String>,
}

impl<S: Settings> Store<S> {
    /// A broken built-in schema is fatal. A broken user file instead leaves
    /// defaults available and reports the error through [Self::problem].
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, Error> {
        let document = Document::<S>::new()?;
        let mut store = Self {
            path: path.into(),
            current: document.defaults.clone(),
            document,
            problem: None,
        };
        let result = store
            .read()
            .and_then(|text| store.save_if_changed(&store.current, &text));
        store.problem = result.err().map(|e| e.to_string());
        Ok(store)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn get(&self) -> &S {
        &self.current
    }
    pub fn defaults(&self) -> &S {
        &self.document.defaults
    }
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    pub fn modified<V: PartialEq>(&self, field: Field<S, V>) -> bool {
        field.get(self.get()) != field.get(self.defaults())
    }

    /// Re-read external edits without reformatting the file.
    pub fn reload(&mut self) -> Result<(), Error> {
        let result = self.read().map(|_| ());
        self.problem = result.as_ref().err().map(ToString::to_string);
        result
    }

    /// Apply the edit to the latest file contents. A malformed file blocks
    /// every mutation, including reset, until the user fixes it.
    pub fn update(&mut self, edit: impl FnOnce(&mut S)) -> Result<(), Error> {
        let result = self.read().and_then(|text| {
            let mut next = self.current.clone();
            edit(&mut next);
            self.save_if_changed(&next, &text)?;
            self.current = next;
            Ok(())
        });
        self.problem = result.as_ref().err().map(ToString::to_string);
        result
    }

    pub fn reset_field<V: Clone>(&mut self, field: Field<S, V>) -> Result<(), Error> {
        let value = field.get(self.defaults()).clone();
        self.update(|s| field.set(s, value))
    }

    pub fn reset(&mut self) -> Result<(), Error> {
        let defaults = self.defaults().clone();
        self.update(|s| *s = defaults)
    }

    fn file_error(&self, source: io::Error) -> Error {
        Error::File {
            path: self.path.clone(),
            source,
        }
    }

    fn read(&mut self) -> Result<String, Error> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound && !self.path.is_symlink() => {
                String::new()
            }
            Err(e) => return Err(self.file_error(e)),
        };
        self.current = self.document.parse(&text)?;
        Ok(text)
    }

    fn save_if_changed(&self, next: &S, previous: &str) -> Result<(), Error> {
        let text = self.document.render(next)?;
        if previous != text {
            replace(&self.path, &text).map_err(|e| self.file_error(e))?;
        }
        Ok(())
    }
}

fn replace(path: &Path, text: &str) -> io::Result<()> {
    // Replace the target atomically, leaving a dotfiles symlink intact.
    let target = if path.is_symlink() {
        path.canonicalize()?
    } else {
        path.to_owned()
    };
    let parent = target
        .parent()
        .ok_or_else(|| io::Error::other("expected a file path"))?;
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(text.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist(target)?;
    Ok(())
}
