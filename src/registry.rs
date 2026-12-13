//! Thread-safe runtime registry for sharing and updating an [`OpenApiSpec`].

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use crate::spec::OpenApiSpec;

/// Shared singleton holding the application's active [`OpenApiSpec`].
///
/// Registered automatically by [`crate::OpenApiServiceProvider`] so applications can either supply
/// an initial specification at startup via [`crate::OpenApiServiceProvider::with_spec`] or update
/// routes and schemas dynamically via [`Self::set_spec`] / [`Self::mutate`].
#[derive(Clone)]
pub struct OpenApiRegistry {
    spec: Arc<RwLock<Arc<OpenApiSpec>>>,
    write_gate: Arc<Mutex<()>>,
    mounted_spec_path: Arc<RwLock<Option<String>>>,
}

impl Default for OpenApiRegistry {
    fn default() -> Self {
        Self::new(OpenApiSpec::default())
    }
}

impl fmt::Debug for OpenApiRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.spec.try_read() {
            Ok(guard) => {
                let spec = Arc::clone(&guard);
                drop(guard);
                f.debug_struct("OpenApiRegistry")
                    .field("title", &spec.info.title)
                    .field("version", &spec.info.version)
                    .field("paths", &spec.paths.len())
                    .field("schemas", &spec.components.schemas.len())
                    .field("security_schemes", &spec.components.security_schemes.len())
                    .finish()
            }
            Err(_) => f
                .debug_struct("OpenApiRegistry")
                .field("state", &"<locked>")
                .finish(),
        }
    }
}

impl OpenApiRegistry {
    /// Creates a new registry wrapping `spec`.
    #[must_use]
    pub fn new(spec: OpenApiSpec) -> Self {
        Self {
            spec: Arc::new(RwLock::new(Arc::new(spec))),
            write_gate: Arc::new(Mutex::new(())),
            mounted_spec_path: Arc::new(RwLock::new(None)),
        }
    }

    /// Creates a new registry containing an empty OpenAPI 3.1 spec with `title` and `version`.
    #[must_use]
    pub fn empty(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self::new(OpenApiSpec::new(title, version))
    }

    /// Returns a cheap `Arc` handle to the current immutable [`OpenApiSpec`] snapshot without
    /// holding any lock after returning.
    #[must_use]
    pub fn snapshot(&self) -> Arc<OpenApiSpec> {
        let guard = self.spec.read().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&guard)
    }

    /// Returns a cloned snapshot of the current [`OpenApiSpec`].
    #[must_use]
    pub fn spec(&self) -> OpenApiSpec {
        (*self.snapshot()).clone()
    }

    /// Replaces the registered [`OpenApiSpec`].
    pub fn set_spec(&self, spec: OpenApiSpec) {
        let _write = self
            .write_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut guard = self.spec.write().unwrap_or_else(PoisonError::into_inner);
        *guard = Arc::new(spec);
    }

    /// Mutates a working copy of the registered [`OpenApiSpec`] and commits it atomically only if
    /// `f` returns without panicking.
    ///
    /// No read lock is held while `f` executes, so reentrant calls to [`Self::read`],
    /// [`Self::spec`], [`Self::snapshot`], or [`fmt::Debug`] inside `f` will not deadlock.
    pub fn mutate<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut OpenApiSpec) -> R,
    {
        let _write = self
            .write_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut candidate = self.spec();
        let result = f(&mut candidate);
        let mut guard = self.spec.write().unwrap_or_else(PoisonError::into_inner);
        *guard = Arc::new(candidate);
        result
    }

    /// Reads a snapshot of the registered [`OpenApiSpec`] without holding any lock during `f`.
    pub fn read<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&OpenApiSpec) -> R,
    {
        let snapshot = self.snapshot();
        f(&snapshot)
    }

    pub(crate) fn set_mounted_spec_path(&self, path: String) {
        let mut guard = self
            .mounted_spec_path
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        *guard = Some(path);
    }

    pub(crate) fn mounted_spec_path(&self) -> Option<String> {
        let guard = self
            .mounted_spec_path
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard.clone()
    }
}
