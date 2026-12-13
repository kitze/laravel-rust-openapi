#![forbid(unsafe_code)]
//! Ergonomic OpenAPI 3.1 spec builder and zero-build interactive Scalar API docs handler for
//! Laravel for Rust.
//!
//! Register [`OpenApiServiceProvider`] in `src/app.rs` to expose `GET /api/openapi.json` and
//! `GET /api/docs` (configurable via `OPENAPI_*` environment variables) backed by a shared
//! [`OpenApiRegistry`], or call [`spec_response`] and [`docs_response`] directly to mount
//! additional API documentation endpoints in two lines.

pub mod config;
pub mod docs;
pub mod error;
pub mod handlers;
pub mod registry;
pub mod schema;
pub mod spec;

use std::fmt;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use tracing::warn;

pub use crate::config::{
    DEFAULT_API_KEY_HEADER, DEFAULT_DOCS_PATH, DEFAULT_SCALAR_CDN_URL, DEFAULT_SPEC_PATH,
    DEFAULT_STORAGE_PREFIX, DEFAULT_SUBTITLE, DEFAULT_THEME, DocsTheme, OpenApiConfig,
};
pub use crate::docs::{
    CspNonce, DocsRenderOptions, DocsSource, html_escape, render_docs_html,
    render_docs_html_with_options, safe_json_for_script, try_render_docs_html,
};
pub use crate::error::OpenApiError;
pub use crate::handlers::{docs_response, docs_response_with_options, spec_response};
pub use crate::registry::OpenApiRegistry;
pub use crate::spec::{
    APPLICATION_JSON, ApiKeyLocation, Components, Contact, HttpMethod, Info, IntoStatusKey,
    License, MediaType, OAuthFlow, OAuthFlows, OPENAPI_VERSION, OpenApiSpec, OpenApiSpecBuilder,
    Operation, Parameter, ParameterLocation, PathItem, RequestBody, ResponseSpec,
    SecurityRequirement, SecurityScheme, Server, Tag,
};

/// Registers [`OpenApiRegistry`] and mounts `GET {OPENAPI_SPEC_PATH}` and `GET {OPENAPI_DOCS_PATH}`.
#[derive(Clone, Default)]
pub struct OpenApiServiceProvider {
    initial_spec: Option<OpenApiSpec>,
    registry: Option<OpenApiRegistry>,
}

impl fmt::Debug for OpenApiServiceProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenApiServiceProvider")
            .field("has_initial_spec", &self.initial_spec.is_some())
            .field("has_registry", &self.registry.is_some())
            .finish()
    }
}

impl OpenApiServiceProvider {
    /// Creates a provider starting with an empty specification initialized from `APP_NAME`.
    ///
    /// Resolve [`OpenApiRegistry`] during boot or inside handlers to populate or update the spec
    /// dynamically via [`OpenApiRegistry::set_spec`] or [`OpenApiRegistry::mutate`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a provider pre-populated with an initial [`OpenApiSpec`].
    #[must_use]
    pub fn with_spec(spec: OpenApiSpec) -> Self {
        Self {
            initial_spec: Some(spec),
            registry: None,
        }
    }

    /// Creates a provider backed by an existing shared [`OpenApiRegistry`].
    #[must_use]
    pub fn with_registry(registry: OpenApiRegistry) -> Self {
        Self {
            initial_spec: None,
            registry: Some(registry),
        }
    }
}

impl ServiceProvider for OpenApiServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        let cfg = app.config().section::<OpenApiConfig>().clone();
        let app_name = app.config().app.name.clone();

        let registry = if let Some(existing) = &self.registry {
            existing.clone()
        } else if let Some(spec) = &self.initial_spec {
            OpenApiRegistry::new(spec.clone())
        } else {
            let title = if app_name.trim().is_empty() {
                "API".to_owned()
            } else {
                app_name
            };
            OpenApiRegistry::empty(title, "1.0.0")
        };

        if !cfg.enabled {
            app.singleton(move |_app| {
                let registry = registry.clone();
                async move { Ok(registry) }
            });
            return;
        }

        let mut spec_path = match cfg.normalized_spec_path() {
            Ok(path) => path,
            Err(err) => {
                warn!("Invalid OPENAPI_SPEC_PATH ({err}); mounting at '{DEFAULT_SPEC_PATH}'.");
                DEFAULT_SPEC_PATH.to_owned()
            }
        };
        let mut docs_path = match cfg.normalized_docs_path() {
            Ok(path) => path,
            Err(err) => {
                warn!("Invalid OPENAPI_DOCS_PATH ({err}); mounting at '{DEFAULT_DOCS_PATH}'.");
                DEFAULT_DOCS_PATH.to_owned()
            }
        };

        if docs_path == spec_path {
            warn!(
                "OPENAPI_DOCS_PATH and OPENAPI_SPEC_PATH resolve to the same path '{docs_path}'; falling back to distinct default paths."
            );
            spec_path = DEFAULT_SPEC_PATH.to_owned();
            docs_path = DEFAULT_DOCS_PATH.to_owned();
        }

        registry.set_mounted_spec_path(spec_path.clone());

        app.singleton(move |_app| {
            let registry = registry.clone();
            async move { Ok(registry) }
        });

        app.routing().routes(move |route| {
            route.get(&spec_path, handlers::spec);
            route.get(&docs_path, handlers::docs);
        });
    }
}
