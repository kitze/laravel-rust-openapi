//! HTTP handlers and standalone response builders for serving OpenAPI JSON and Scalar UI docs.

use laravel::config::Section;
use laravel::container::Inject;
use laravel::prelude::*;
use tracing::error;

use crate::config::OpenApiConfig;
use crate::docs::{
    CspNonce, DocsRenderOptions, DocsSource, render_docs_html_with_allowed_origins,
    trusted_origins_for_source,
};
use crate::registry::OpenApiRegistry;
use crate::spec::OpenApiSpec;

/// Builds a `200 OK` JSON HTTP response for any [`OpenApiSpec`].
///
/// Use this alongside [`docs_response`] when mounting multiple independent OpenAPI documents in
/// one application (e.g., `/api/openapi.json` plus `/api/mobile/openapi.json`).
pub fn spec_response(spec: &OpenApiSpec) -> laravel::Result<Response> {
    let body = serde_json::to_vec(spec).map_err(|err| {
        error!(error = %err, "Failed to serialize OpenAPI spec");
        laravel::abort_with(500, "Failed to serialize OpenAPI specification.")
    })?;

    Ok(Response::new(body)
        .with_header("content-type", "application/json; charset=utf-8")
        .with_header("x-content-type-options", "nosniff")
        .with_header("cache-control", "no-store"))
}

/// Builds a `200 OK` HTML HTTP response rendering the interactive Scalar API docs page.
///
/// Returns `404 Not Found` when `config.enabled` is `false`, and fails closed (`500`) if
/// `config.scalar_cdn_url`, `config.spec_path`, or `config.api_key_header` fails validation.
pub fn docs_response<'a>(
    source: impl Into<DocsSource<'a>>,
    config: &OpenApiConfig,
    nonce: Option<&str>,
) -> laravel::Result<Response> {
    if !config.enabled {
        return Err(laravel::abort(404));
    }
    let source = source.into();
    let allowed_origins = trusted_origins_for_source(source);
    let options = DocsRenderOptions::try_from_config(source, config, None, nonce).map_err(|err| {
        error!(error = %err, "Invalid OpenAPI docs configuration");
        laravel::abort_with(500, "OpenAPI docs configuration is invalid.")
    })?;
    docs_response_with_options_and_origins(&options, &allowed_origins)
}

/// Builds a `200 OK` HTML HTTP response directly from [`DocsRenderOptions`].
pub fn docs_response_with_options(options: &DocsRenderOptions) -> laravel::Result<Response> {
    docs_response_with_options_and_origins(options, &[])
}

fn docs_response_with_options_and_origins(
    options: &DocsRenderOptions,
    extra_allowed_origins: &[String],
) -> laravel::Result<Response> {
    options.validate().map_err(|err| {
        error!(error = %err, "Invalid OpenAPI docs render options");
        laravel::abort_with(500, "OpenAPI docs configuration is invalid.")
    })?;

    let html = render_docs_html_with_allowed_origins(options, extra_allowed_origins);
    Ok(Response::new(html)
        .with_header("content-type", "text/html; charset=utf-8")
        .with_header("x-content-type-options", "nosniff")
        .with_header("referrer-policy", "same-origin")
        .with_header("cache-control", "no-store"))
}

/// Route handler for `GET {OPENAPI_SPEC_PATH}` (default `/api/openapi.json`).
pub async fn spec(
    registry: Inject<OpenApiRegistry>,
    config: Section<OpenApiConfig>,
) -> laravel::Result<Response> {
    if !config.enabled {
        return Err(laravel::abort(404));
    }
    registry.read(spec_response)
}

/// Route handler for `GET {OPENAPI_DOCS_PATH}` (default `/api/docs`).
///
/// Automatically reads an optional [`CspNonce`] from request extensions if CSP middleware attached
/// one, and falls back to `APP_NAME` when neither `OPENAPI_TITLE` nor `spec.info.title` is set.
pub async fn docs(
    registry: Inject<OpenApiRegistry>,
    config: Section<OpenApiConfig>,
    app_config: Section<laravel::config::app::App>,
    request: Request,
) -> laravel::Result<Response> {
    if !config.enabled {
        return Err(laravel::abort(404));
    }
    let nonce = request.extension::<CspNonce>().map(CspNonce::as_str);
    let current_spec = registry.snapshot();
    let allowed_origins = trusted_origins_for_source(DocsSource::Spec(&current_spec));

    let effective_config = match registry.mounted_spec_path() {
        Some(mounted)
            if config.normalized_spec_path().is_err()
                || config.normalized_spec_path().ok().as_deref() != Some(mounted.as_str()) =>
        {
            let mut cloned = (*config).clone();
            cloned.spec_path = mounted;
            Some(cloned)
        }
        _ => None,
    };
    let active_config = effective_config.as_ref().unwrap_or(&config);

    let options = DocsRenderOptions::try_from_config(
        &*current_spec,
        active_config,
        Some(app_config.name.as_str()),
        nonce,
    )
    .map_err(|err| {
        error!(error = %err, "Invalid OpenAPI docs configuration");
        laravel::abort_with(500, "OpenAPI docs configuration is invalid.")
    })?;
    docs_response_with_options_and_origins(&options, &allowed_origins)
}
