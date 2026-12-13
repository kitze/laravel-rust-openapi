//! Environment-backed configuration for `laravel-rust-openapi`.

use std::fmt;

use laravel::config::Section;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::OpenApiError;

pub const DEFAULT_DOCS_PATH: &str = "/api/docs";
pub const DEFAULT_SPEC_PATH: &str = "/api/openapi.json";
pub const DEFAULT_SUBTITLE: &str = "REST API Reference";
pub const DEFAULT_SCALAR_CDN_URL: &str = "https://cdn.jsdelivr.net/npm/@scalar/api-reference";
pub const DEFAULT_THEME: &str = "system";
pub const DEFAULT_API_KEY_HEADER: &str = "x-api-key";
pub const DEFAULT_STORAGE_PREFIX: &str = "laravel-openapi";

/// Theme preference for the interactive Scalar API docs page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DocsTheme {
    /// Follow the browser's `prefers-color-scheme` media query.
    #[default]
    System,
    /// Always use light theme.
    Light,
    /// Always use dark theme.
    Dark,
}

impl DocsTheme {
    /// Lowercase string representation stored in `localStorage` and config JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// Parses `"light"`, `"dark"`, or `"system"` (case-insensitive), falling back to `System`.
    #[must_use]
    pub fn parse_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
}

/// Configuration for `laravel-rust-openapi`, discovered automatically by
/// [`crate::OpenApiServiceProvider`].
#[derive(Clone, Section)]
#[non_exhaustive]
pub struct OpenApiConfig {
    /// Enable or disable the mounted `/api/docs` and `/api/openapi.json` endpoints (`true` by default).
    #[env("OPENAPI_ENABLED", default = true)]
    pub enabled: bool,

    /// Path serving the interactive Scalar UI HTML page (default `"/api/docs"`).
    #[env("OPENAPI_DOCS_PATH", default = "/api/docs")]
    pub docs_path: String,

    /// Path serving the OpenAPI 3.1 JSON document (default `"/api/openapi.json"`).
    #[env("OPENAPI_SPEC_PATH", default = "/api/openapi.json")]
    pub spec_path: String,

    /// Optional explicit page/toolbar title (defaults to empty, falling back to spec title or `APP_NAME`).
    #[env("OPENAPI_TITLE", default = "")]
    pub title: String,

    /// Subtitle displayed beneath the title in the docs toolbar.
    #[env("OPENAPI_SUBTITLE", default = "REST API Reference")]
    pub subtitle: String,

    /// Script URL for Scalar API Reference: either an `https://` URL or a root-relative self-hosted path
    /// like `"/vendor/scalar.js"`.
    #[env(
        "OPENAPI_SCALAR_CDN_URL",
        default = "https://cdn.jsdelivr.net/npm/@scalar/api-reference"
    )]
    pub scalar_cdn_url: String,

    /// Default UI theme when the visitor has not saved a preference (`"system"`, `"light"`, or `"dark"`).
    #[env("OPENAPI_DEFAULT_THEME", default = "system")]
    pub default_theme: String,

    /// Header name injected from the saved API key credential (default `"x-api-key"`).
    #[env("OPENAPI_API_KEY_HEADER", default = "x-api-key")]
    pub api_key_header: String,

    /// Key prefix used for persisting theme, API key, and Bearer token in `localStorage`.
    #[env("OPENAPI_STORAGE_PREFIX", default = "laravel-openapi")]
    pub storage_prefix: String,

    /// When `true` and a spec is supplied, embeds the OpenAPI JSON directly in the Scalar config
    /// instead of fetching `OPENAPI_SPEC_PATH` at runtime (default `false`).
    #[env("OPENAPI_ALLOW_INLINE_SPEC", default = false)]
    pub allow_inline_spec: bool,
}

impl fmt::Debug for OpenApiConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenApiConfig")
            .field("enabled", &self.enabled)
            .field("docs_path", &self.docs_path)
            .field("spec_path", &self.spec_path)
            .field("title", &self.title)
            .field("subtitle", &self.subtitle)
            .field(
                "scalar_cdn_url",
                &sanitize_script_url_for_debug(&self.scalar_cdn_url),
            )
            .field("default_theme", &self.default_theme)
            .field("api_key_header", &self.api_key_header)
            .field("storage_prefix", &self.storage_prefix)
            .field("allow_inline_spec", &self.allow_inline_spec)
            .finish()
    }
}

impl OpenApiConfig {
    /// Creates an [`OpenApiConfig`] initialized with standard defaults.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Validates all security-sensitive fields (`docs_path`, `spec_path`, `scalar_cdn_url`,
    /// `api_key_header`).
    pub fn validate(&self) -> Result<(), OpenApiError> {
        let docs_path = self.normalized_docs_path()?;
        let spec_path = self.normalized_spec_path()?;
        if docs_path == spec_path {
            return Err(OpenApiError::InvalidConfig(
                "OPENAPI_DOCS_PATH and OPENAPI_SPEC_PATH must be distinct.".to_owned(),
            ));
        }
        self.validated_scalar_cdn_url()?;
        self.validated_api_key_header()?;
        Ok(())
    }

    /// Validates and normalizes `OPENAPI_DOCS_PATH`.
    pub fn normalized_docs_path(&self) -> Result<String, OpenApiError> {
        validate_route_path(&self.docs_path, "OPENAPI_DOCS_PATH")
    }

    /// Validates and normalizes `OPENAPI_SPEC_PATH`.
    pub fn normalized_spec_path(&self) -> Result<String, OpenApiError> {
        validate_route_path(&self.spec_path, "OPENAPI_SPEC_PATH")
    }

    /// Validates `OPENAPI_SCALAR_CDN_URL`.
    ///
    /// Accepts either:
    /// - an `https://` URL with a host and no embedded credentials, or
    /// - a clean root-relative self-hosted path such as `"/vendor/scalar.js"`.
    ///
    /// Rejects `javascript:`, `data:`, `http:`, protocol-relative `//...`, path traversal (`..`),
    /// whitespace, control characters, and HTML metacharacters.
    pub fn validated_scalar_cdn_url(&self) -> Result<String, OpenApiError> {
        validate_scalar_script_url(&self.scalar_cdn_url)
    }

    /// Validates `OPENAPI_API_KEY_HEADER` as a safe HTTP header token.
    pub fn validated_api_key_header(&self) -> Result<String, OpenApiError> {
        validate_header_name(&self.api_key_header)
    }

    /// Returns a validated header name or falls back to [`DEFAULT_API_KEY_HEADER`].
    #[must_use]
    pub fn normalized_api_key_header(&self) -> String {
        self.validated_api_key_header()
            .unwrap_or_else(|_| DEFAULT_API_KEY_HEADER.to_owned())
    }

    /// Returns the normalized default [`DocsTheme`].
    #[must_use]
    pub fn normalized_default_theme(&self) -> DocsTheme {
        DocsTheme::parse_lossy(&self.default_theme)
    }

    /// Returns a sanitized `localStorage` key prefix, falling back to [`DEFAULT_STORAGE_PREFIX`].
    #[must_use]
    pub fn normalized_storage_prefix(&self) -> String {
        sanitize_storage_prefix(&self.storage_prefix)
    }

    /// Resolves the displayed docs title in priority order:
    /// `OPENAPI_TITLE` -> spec `info.title` -> `APP_NAME` -> `"API Reference"`.
    #[must_use]
    pub fn resolve_title(&self, spec_title: Option<&str>, app_name: Option<&str>) -> String {
        for candidate in [Some(self.title.as_str()), spec_title, app_name] {
            if let Some(text) = candidate.map(str::trim).filter(|s| !s.is_empty()) {
                return text.to_owned();
            }
        }
        "API Reference".to_owned()
    }
}

pub(crate) fn validate_route_path(raw: &str, env_name: &str) -> Result<String, OpenApiError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if !trimmed.starts_with('/')
        || trimmed.len() < 2
        || trimmed.starts_with("//")
        || trimmed.contains("//")
        || trimmed.contains("..")
        || trimmed.contains('\\')
        || trimmed.bytes().any(|b| {
            b.is_ascii_control()
                || b.is_ascii_whitespace()
                || matches!(b, b'<' | b'>' | b'"' | b'\'' | b'`')
        })
    {
        return Err(OpenApiError::InvalidConfig(format!(
            "Invalid {env_name}; must be a clean root-relative path like '/api/docs'."
        )));
    }
    Ok(trimmed.to_owned())
}

pub(crate) fn validate_scalar_script_url(raw: &str) -> Result<String, OpenApiError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(OpenApiError::InvalidConfig(
            "OPENAPI_SCALAR_CDN_URL must not be empty.".to_owned(),
        ));
    }
    if trimmed.bytes().any(|b| {
        b.is_ascii_control()
            || b.is_ascii_whitespace()
            || matches!(b, b'<' | b'>' | b'"' | b'\'' | b'`' | b'\\')
    }) {
        return Err(OpenApiError::InvalidConfig(
            "OPENAPI_SCALAR_CDN_URL contains forbidden characters.".to_owned(),
        ));
    }

    // Allow self-hosted root-relative paths like "/vendor/scalar.js",
    // but reject protocol-relative URLs ("//evil.example/scalar.js") and path traversal.
    if trimmed.starts_with('/') {
        if trimmed.starts_with("//") || trimmed.len() < 2 || trimmed.contains("..") {
            return Err(OpenApiError::InvalidConfig(
                "Invalid relative OPENAPI_SCALAR_CDN_URL; must be a clean root-relative path like '/vendor/scalar.js'."
                    .to_owned(),
            ));
        }
        return Ok(trimmed.to_owned());
    }

    let parsed = Url::parse(trimmed).map_err(|err| {
        OpenApiError::InvalidConfig(format!("Invalid OPENAPI_SCALAR_CDN_URL: {err}"))
    })?;

    if parsed.scheme() != "https" {
        return Err(OpenApiError::InvalidConfig(format!(
            "OPENAPI_SCALAR_CDN_URL scheme '{}' is not allowed; expected an https:// URL or root-relative path.",
            parsed.scheme()
        )));
    }
    if parsed.host_str().is_none() {
        return Err(OpenApiError::InvalidConfig(
            "OPENAPI_SCALAR_CDN_URL must include a host.".to_owned(),
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(OpenApiError::InvalidConfig(
            "OPENAPI_SCALAR_CDN_URL must not embed credentials.".to_owned(),
        ));
    }

    Ok(parsed.to_string())
}

pub(crate) fn validate_header_name(raw: &str) -> Result<String, OpenApiError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(OpenApiError::InvalidConfig(
            "Invalid OPENAPI_API_KEY_HEADER; must be a non-empty HTTP header token.".to_owned(),
        ));
    }
    Ok(trimmed.to_ascii_lowercase())
}

pub(crate) fn sanitize_storage_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    if !trimmed.is_empty()
        && trimmed.len() <= 64
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
    {
        trimmed.to_owned()
    } else {
        DEFAULT_STORAGE_PREFIX.to_owned()
    }
}

pub(crate) fn sanitize_script_url_for_debug(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with('/') && !trimmed.starts_with("//") {
        let base = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
        return base.to_owned();
    }
    match Url::parse(trimmed) {
        Ok(mut parsed) => {
            if !parsed.username().is_empty() || parsed.password().is_some() {
                let _ = parsed.set_username("[REDACTED]");
                let _ = parsed.set_password(None);
            }
            if parsed.query().is_some() {
                parsed.set_query(Some("[REDACTED]"));
            }
            parsed.set_fragment(None);
            parsed.to_string()
        }
        Err(_) => "[INVALID_URL]".to_owned(),
    }
}
