//! Thread-safe runtime registry for sharing and updating an [`OpenApiSpec`].

use std::fmt;
use std::sync::{Arc, PoisonError, RwLock};

use crate::spec::OpenApiSpec;

/// Shared singleton holding the application's active [`OpenApiSpec`].
///
/// Registered automatically by [`crate::OpenApiServiceProvider`] so applications can either supply
/// an initial specification at startup via [`crate::OpenApiServiceProvider::with_spec`] or update
/// routes and schemas dynamically via [`Self::set_spec`] / [`Self::mutate`].
#[derive(Clone)]
pub struct OpenApiRegistry {
    spec: Arc<RwLock<OpenApiSpec>>,
}

impl Default for OpenApiRegistry {
    fn default() -> Self {
        Self::new(OpenApiSpec::default())
    }
}

impl fmt::Debug for OpenApiRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let guard = self.spec.read().unwrap_or_else(PoisonError::into_inner);
        f.debug_struct("OpenApiRegistry")
            .field("title", &guard.info.title)
            .field("version", &guard.info.version)
            .field("paths", &guard.paths.len())
            .field("schemas", &guard.components.schemas.len())
            .field("security_schemes", &guard.components.security_schemes.len())
            .finish()
    }
}

impl OpenApiRegistry {
    /// Creates a new registry wrapping `spec`.
    #[must_use]
    pub fn new(spec: OpenApiSpec) -> Self {
        Self {
            spec: Arc::new(RwLock::new(spec)),
        }
    }

    /// Creates a new registry containing an empty OpenAPI 3.1 spec with `title` and `version`.
    #[must_use]
    pub fn empty(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self::new(OpenApiSpec::new(title, version))
    }

    /// Returns a cloned snapshot of the current [`OpenApiSpec`].
    #[must_use]
    pub fn spec(&self) -> OpenApiSpec {
        self.spec
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Replaces the registered [`OpenApiSpec`].
    pub fn set_spec(&self, spec: OpenApiSpec) {
        let mut guard = self.spec.write().unwrap_or_else(PoisonError::into_inner);
        *guard = spec;
    }

    /// Mutates the registered [`OpenApiSpec`] in place while holding a write lock.
    pub fn mutate<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut OpenApiSpec) -> R,
    {
        let mut guard = self.spec.write().unwrap_or_else(PoisonError::into_inner);
        f(&mut guard)
    }

    /// Reads the registered [`OpenApiSpec`] by reference without cloning.
    pub fn read<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&OpenApiSpec) -> R,
    {
        let guard = self.spec.read().unwrap_or_else(PoisonError::into_inner);
        f(&guard)
    }
}
