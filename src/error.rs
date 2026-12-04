use thiserror::Error;

/// Errors produced while validating or serializing OpenAPI specifications and configuration.
#[derive(Debug, Error)]
pub enum OpenApiError {
    /// The OpenAPI version string is empty or does not target OpenAPI 3.1.
    #[error("OpenAPI version '{version}' is invalid; expected a 3.1.x version string.")]
    InvalidVersion { version: String },

    /// The specification title is empty or whitespace-only.
    #[error("OpenAPI spec info.title must not be empty.")]
    EmptyTitle,

    /// The specification version is empty or whitespace-only.
    #[error("OpenAPI spec info.version must not be empty.")]
    EmptyVersion,

    /// A path key does not start with `/` or contains invalid characters.
    #[error(
        "OpenAPI path '{path}' is invalid; paths must start with '/' and contain no control characters or whitespace."
    )]
    InvalidPath { path: String },

    /// A component security scheme name is empty or whitespace-only.
    #[error("OpenAPI security scheme name must not be empty.")]
    EmptySecuritySchemeName,

    /// A component security scheme definition has invalid fields.
    #[error("OpenAPI security scheme '{name}' is invalid: {reason}")]
    InvalidSecurityScheme { name: String, reason: String },

    /// A component schema name is empty or whitespace-only.
    #[error("OpenAPI component schema name must not be empty.")]
    EmptySchemaName,

    /// A server entry has an empty URL.
    #[error("OpenAPI server URL must not be empty.")]
    EmptyServerUrl,

    /// An [`crate::OpenApiConfig`] setting failed validation.
    #[error("Invalid OpenAPI configuration: {0}")]
    InvalidConfig(String),

    /// JSON serialization failed.
    #[error("Failed to serialize OpenAPI JSON: {0}")]
    Serialization(#[from] serde_json::Error),
}
