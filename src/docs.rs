//! Zero-build interactive Scalar API Reference HTML rendering with CSP nonce support,
//! Light / Dark / System theme toggle, and `localStorage` credential persistence.

use std::fmt;

use serde::Serialize;
use tracing::warn;
use url::{Host, Url};

use crate::config::{
    DEFAULT_API_KEY_HEADER, DEFAULT_SCALAR_CDN_URL, DEFAULT_SPEC_PATH, DEFAULT_SUBTITLE, DocsTheme,
    OpenApiConfig, sanitize_script_url_for_debug, sanitize_storage_prefix, validate_header_name,
    validate_route_path, validate_scalar_script_url,
};
use crate::error::OpenApiError;
use crate::spec::OpenApiSpec;

/// Typed request extension carrying a per-request Content-Security-Policy nonce.
///
/// Insert this in your CSP middleware (`request.extensions_mut().insert(CspNonce(nonce))`) and
/// [`crate::handlers::docs`] will automatically attach `nonce="..."` to every `<style>` and
/// `<script>` tag in the rendered Scalar docs page.
#[derive(Clone, PartialEq, Eq)]
pub struct CspNonce(pub String);

impl CspNonce {
    /// Creates a new [`CspNonce`].
    #[must_use]
    pub fn new(nonce: impl Into<String>) -> Self {
        Self(nonce.into())
    }

    /// Returns the raw nonce value.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for CspNonce {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let display = if self.0.trim().is_empty() {
            ""
        } else {
            "[REDACTED]"
        };
        f.debug_tuple("CspNonce").field(&display).finish()
    }
}

/// Input accepted by [`render_docs_html`] and [`crate::handlers::docs_response`]: either a full
/// [`OpenApiSpec`] or a display title string.
#[derive(Debug, Clone, Copy)]
pub enum DocsSource<'a> {
    /// Render docs for an [`OpenApiSpec`] (uses `spec.info.title` for title fallback and supports
    /// inline embedding when `OPENAPI_ALLOW_INLINE_SPEC=true`).
    Spec(&'a OpenApiSpec),
    /// Render docs using only a title string (spec is loaded from `spec_path`).
    Title(&'a str),
}

impl<'a> From<&'a OpenApiSpec> for DocsSource<'a> {
    fn from(spec: &'a OpenApiSpec) -> Self {
        Self::Spec(spec)
    }
}

impl<'a> From<&'a str> for DocsSource<'a> {
    fn from(title: &'a str) -> Self {
        Self::Title(title)
    }
}

impl<'a> From<&'a String> for DocsSource<'a> {
    fn from(title: &'a String) -> Self {
        Self::Title(title.as_str())
    }
}

/// Complete rendering parameters for the interactive Scalar API docs page.
#[derive(Clone, PartialEq)]
pub struct DocsRenderOptions {
    /// Display title shown in `<title>` and the sticky toolbar.
    pub title: String,
    /// Subtitle shown below the title in the toolbar.
    pub subtitle: String,
    /// URL pointing to the OpenAPI 3.1 JSON document (e.g. `"/api/openapi.json"`).
    pub spec_url: String,
    /// Scalar standalone script URL (`https://...` or self-hosted `/vendor/scalar.js`).
    pub scalar_cdn_url: String,
    /// Default UI theme when no preference is stored in `localStorage`.
    pub default_theme: DocsTheme,
    /// HTTP header name used when injecting the saved API key credential.
    pub api_key_header: String,
    /// Prefix for `localStorage` keys (theme, API key, Bearer token).
    pub storage_prefix: String,
    /// Optional inline specification embedded directly in the page's Scalar configuration.
    pub inline_spec: Option<OpenApiSpec>,
    /// Optional per-request CSP nonce applied to all `<style>` and `<script>` tags.
    pub nonce: Option<String>,
}

impl fmt::Debug for DocsRenderOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DocsRenderOptions")
            .field("title", &self.title)
            .field("subtitle", &self.subtitle)
            .field("spec_url", &self.spec_url)
            .field(
                "scalar_cdn_url",
                &sanitize_script_url_for_debug(&self.scalar_cdn_url),
            )
            .field("default_theme", &self.default_theme)
            .field("api_key_header", &self.api_key_header)
            .field("storage_prefix", &self.storage_prefix)
            .field("has_inline_spec", &self.inline_spec.is_some())
            .field("nonce", &self.nonce.as_ref().map(|_| "[REDACTED]"))
            .finish()
    }
}

impl Default for DocsRenderOptions {
    fn default() -> Self {
        Self {
            title: "API Reference".to_owned(),
            subtitle: DEFAULT_SUBTITLE.to_owned(),
            spec_url: DEFAULT_SPEC_PATH.to_owned(),
            scalar_cdn_url: DEFAULT_SCALAR_CDN_URL.to_owned(),
            default_theme: DocsTheme::System,
            api_key_header: DEFAULT_API_KEY_HEADER.to_owned(),
            storage_prefix: crate::config::DEFAULT_STORAGE_PREFIX.to_owned(),
            inline_spec: None,
            nonce: None,
        }
    }
}

impl DocsRenderOptions {
    /// Builds [`DocsRenderOptions`] from a spec or title and [`OpenApiConfig`], falling back to
    /// safe defaults if any configured URL/path is malformed.
    #[must_use]
    pub fn from_config<'a>(source: impl Into<DocsSource<'a>>, config: &OpenApiConfig) -> Self {
        let source = source.into();
        let (spec_title, inline_spec) = match source {
            DocsSource::Spec(spec) => (
                Some(spec.info.title.as_str()),
                config.allow_inline_spec.then(|| spec.clone()),
            ),
            DocsSource::Title(title) => (Some(title), None),
        };

        let spec_url = match config.normalized_spec_path() {
            Ok(path) => path,
            Err(err) => {
                warn!("Invalid OPENAPI_SPEC_PATH ({err}); falling back to '{DEFAULT_SPEC_PATH}'.");
                DEFAULT_SPEC_PATH.to_owned()
            }
        };

        let scalar_cdn_url = match config.validated_scalar_cdn_url() {
            Ok(url) => url,
            Err(err) => {
                warn!(
                    "Invalid OPENAPI_SCALAR_CDN_URL ({err}); falling back to '{DEFAULT_SCALAR_CDN_URL}'."
                );
                DEFAULT_SCALAR_CDN_URL.to_owned()
            }
        };

        let subtitle = resolve_subtitle(config);

        Self {
            title: config.resolve_title(spec_title, None),
            subtitle,
            spec_url,
            scalar_cdn_url,
            default_theme: config.normalized_default_theme(),
            api_key_header: config.normalized_api_key_header(),
            storage_prefix: config.normalized_storage_prefix(),
            inline_spec,
            nonce: None,
        }
    }

    /// Strictly validates configuration fields and constructs [`DocsRenderOptions`].
    pub fn try_from_config<'a>(
        source: impl Into<DocsSource<'a>>,
        config: &OpenApiConfig,
        app_name: Option<&str>,
        nonce: Option<&str>,
    ) -> Result<Self, OpenApiError> {
        let source = source.into();
        let (spec_title, inline_spec) = match source {
            DocsSource::Spec(spec) => (
                Some(spec.info.title.as_str()),
                config.allow_inline_spec.then(|| spec.clone()),
            ),
            DocsSource::Title(title) => (Some(title), None),
        };

        let spec_url = config.normalized_spec_path()?;
        let scalar_cdn_url = config.validated_scalar_cdn_url()?;
        let api_key_header = config.validated_api_key_header()?;

        Ok(Self {
            title: config.resolve_title(spec_title, app_name),
            subtitle: resolve_subtitle(config),
            spec_url,
            scalar_cdn_url,
            default_theme: config.normalized_default_theme(),
            api_key_header,
            storage_prefix: config.normalized_storage_prefix(),
            inline_spec,
            nonce: normalize_nonce(nonce),
        })
    }

    /// Validates security-sensitive URL and header fields on these options.
    pub fn validate(&self) -> Result<(), OpenApiError> {
        validate_route_path(&self.spec_url, "OPENAPI_SPEC_PATH")?;
        validate_scalar_script_url(&self.scalar_cdn_url)?;
        validate_header_name(&self.api_key_header)?;
        Ok(())
    }

    /// Sets the page/toolbar title.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Sets the toolbar subtitle.
    #[must_use]
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = subtitle.into();
        self
    }

    /// Sets the OpenAPI JSON endpoint URL.
    #[must_use]
    pub fn spec_url(mut self, spec_url: impl Into<String>) -> Self {
        self.spec_url = spec_url.into();
        self
    }

    /// Sets the Scalar script URL.
    #[must_use]
    pub fn scalar_cdn_url(mut self, scalar_cdn_url: impl Into<String>) -> Self {
        self.scalar_cdn_url = scalar_cdn_url.into();
        self
    }

    /// Sets the default theme.
    #[must_use]
    pub fn default_theme(mut self, theme: DocsTheme) -> Self {
        self.default_theme = theme;
        self
    }

    /// Sets the API key header name.
    #[must_use]
    pub fn api_key_header(mut self, header: impl Into<String>) -> Self {
        self.api_key_header = header.into();
        self
    }

    /// Sets the `localStorage` prefix.
    #[must_use]
    pub fn storage_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.storage_prefix = prefix.into();
        self
    }

    /// Embeds `spec` inline inside the Scalar configuration.
    #[must_use]
    pub fn inline_spec(mut self, spec: OpenApiSpec) -> Self {
        self.inline_spec = Some(spec);
        self
    }

    /// Attaches a CSP nonce to every `<style>` and `<script>` tag.
    #[must_use]
    pub fn nonce(mut self, nonce: Option<&str>) -> Self {
        self.nonce = normalize_nonce(nonce);
        self
    }

    /// Renders these options to a complete, standalone HTML document.
    #[must_use]
    pub fn render(&self) -> String {
        render_docs_html_with_options(self)
    }
}

/// Renders the standalone interactive Scalar API docs HTML document from an [`OpenApiSpec`] or
/// title string and [`OpenApiConfig`].
#[must_use]
pub fn render_docs_html<'a>(
    source: impl Into<DocsSource<'a>>,
    config: &OpenApiConfig,
    nonce: Option<&str>,
) -> String {
    let source = source.into();
    let allowed_origins = trusted_origins_for_source(source);
    let options = DocsRenderOptions::from_config(source, config).nonce(nonce);
    render_docs_html_with_allowed_origins(&options, &allowed_origins)
}

/// Validates config fields strictly before rendering the interactive Scalar API docs HTML page.
pub fn try_render_docs_html<'a>(
    source: impl Into<DocsSource<'a>>,
    config: &OpenApiConfig,
    app_name: Option<&str>,
    nonce: Option<&str>,
) -> Result<String, OpenApiError> {
    let source = source.into();
    let allowed_origins = trusted_origins_for_source(source);
    let options = DocsRenderOptions::try_from_config(source, config, app_name, nonce)?;
    Ok(render_docs_html_with_allowed_origins(
        &options,
        &allowed_origins,
    ))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EmbeddedClientConfig<'a> {
    spec_url: &'a str,
    inline_spec: Option<&'a OpenApiSpec>,
    default_theme: &'static str,
    api_key_header: &'a str,
    storage_prefix: &'a str,
    allowed_origins: &'a [String],
}

/// Renders a complete, zero-build, CSP-friendly HTML document hosting Scalar API Reference.
#[must_use]
pub fn render_docs_html_with_options(options: &DocsRenderOptions) -> String {
    render_docs_html_with_allowed_origins(options, &[])
}

pub(crate) fn render_docs_html_with_allowed_origins(
    options: &DocsRenderOptions,
    extra_allowed_origins: &[String],
) -> String {
    let safe_scalar_url = validate_scalar_script_url(&options.scalar_cdn_url).unwrap_or_else(|_| {
        warn!(
            "Unsafe scalar_cdn_url supplied to render_docs_html_with_options; falling back to default."
        );
        DEFAULT_SCALAR_CDN_URL.to_owned()
    });
    let safe_spec_url = validate_route_path(&options.spec_url, "OPENAPI_SPEC_PATH")
        .unwrap_or_else(|_| DEFAULT_SPEC_PATH.to_owned());
    let safe_api_key_header = validate_header_name(&options.api_key_header)
        .unwrap_or_else(|_| DEFAULT_API_KEY_HEADER.to_owned());
    let safe_storage_prefix = sanitize_storage_prefix(&options.storage_prefix);

    let mut allowed_origins: Vec<String> = Vec::new();
    for origin in extra_allowed_origins {
        if let Some(normalized) = normalize_trusted_origin(origin)
            && !allowed_origins.contains(&normalized)
        {
            allowed_origins.push(normalized);
        }
    }
    if let Some(spec) = options.inline_spec.as_ref() {
        for origin in extract_trusted_server_origins(spec) {
            if !allowed_origins.contains(&origin) {
                allowed_origins.push(origin);
            }
        }
    }

    let title = if options.title.trim().is_empty() {
        "API Reference"
    } else {
        options.title.trim()
    };
    let subtitle = options.subtitle.trim();

    let escaped_title = html_escape(title);
    let escaped_subtitle = html_escape(subtitle);
    let escaped_spec_url = html_escape(&safe_spec_url);
    let escaped_scalar_url = html_escape(&safe_scalar_url);
    let escaped_api_key_header = html_escape(&safe_api_key_header);

    let nonce_attr = match normalize_nonce(options.nonce.as_deref()) {
        Some(nonce) => format!(r#" nonce="{}""#, html_escape(&nonce)),
        None => String::new(),
    };

    let client_config = EmbeddedClientConfig {
        spec_url: &safe_spec_url,
        inline_spec: options.inline_spec.as_ref(),
        default_theme: options.default_theme.as_str(),
        api_key_header: &safe_api_key_header,
        storage_prefix: &safe_storage_prefix,
        allowed_origins: &allowed_origins,
    };
    let embedded_config_json = safe_json_for_script(&client_config).unwrap_or_else(|_| {
        r#"{"specUrl":"/api/openapi.json","inlineSpec":null,"defaultTheme":"system","apiKeyHeader":"x-api-key","storagePrefix":"laravel-openapi","allowedOrigins":[]}"#.to_owned()
    });

    let subtitle_markup = if subtitle.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="docs-toolbar__subtitle">{escaped_subtitle}</div>"#)
    };

    format!(
        r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>{escaped_title}</title>
    <style{nonce_attr}>
      :root {{
        color-scheme: light;
        --docs-bg: #f4f7fb;
        --docs-fg: #0f172a;
        --docs-muted: #475569;
        --docs-panel: rgba(255, 255, 255, 0.9);
        --docs-input-bg: #ffffff;
        --docs-border: rgba(15, 23, 42, 0.12);
        --docs-shadow: 0 12px 32px rgba(15, 23, 42, 0.08);
        --docs-accent: #2563eb;
        --docs-accent-fg: #ffffff;
        --docs-success: #16a34a;
      }}

      :root[data-theme="dark"] {{
        color-scheme: dark;
        --docs-bg: #090d14;
        --docs-fg: #e5edf7;
        --docs-muted: #94a3b8;
        --docs-panel: rgba(12, 18, 28, 0.9);
        --docs-input-bg: rgba(15, 23, 42, 0.92);
        --docs-border: rgba(148, 163, 184, 0.18);
        --docs-shadow: 0 18px 42px rgba(0, 0, 0, 0.48);
        --docs-accent: #60a5fa;
        --docs-accent-fg: #061224;
        --docs-success: #4ade80;
      }}

      * {{ box-sizing: border-box; }}
      html, body {{
        margin: 0;
        padding: 0;
        min-height: 100%;
        background: var(--docs-bg);
        color: var(--docs-fg);
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
      }}

      .docs-header {{
        position: sticky;
        top: 0;
        z-index: 40;
        border-bottom: 1px solid var(--docs-border);
        background: var(--docs-panel);
        backdrop-filter: blur(16px);
        box-shadow: var(--docs-shadow);
      }}

      .docs-toolbar {{
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 12px 16px;
        padding: 12px 20px;
      }}

      .docs-toolbar__brand {{
        display: flex;
        flex-direction: column;
        gap: 2px;
        min-width: 0;
      }}

      .docs-toolbar__title {{
        font-size: 14px;
        font-weight: 700;
        letter-spacing: 0.04em;
        line-height: 1.3;
      }}

      .docs-toolbar__subtitle {{
        font-size: 12px;
        color: var(--docs-muted);
        line-height: 1.3;
      }}

      .docs-toolbar__actions {{
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }}

      .docs-btn {{
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 6px;
        min-height: 36px;
        padding: 0 14px;
        border: 1px solid var(--docs-border);
        border-radius: 999px;
        background: transparent;
        color: inherit;
        font: inherit;
        font-size: 13px;
        font-weight: 600;
        text-decoration: none;
        cursor: pointer;
        transition: border-color 120ms ease, background-color 120ms ease;
      }}

      .docs-btn:hover {{
        border-color: var(--docs-accent);
      }}

      .docs-btn--primary {{
        border-color: transparent;
        background: var(--docs-accent);
        color: var(--docs-accent-fg);
      }}

      .docs-dot {{
        width: 7px;
        height: 7px;
        border-radius: 999px;
        background: var(--docs-muted);
        opacity: 0.45;
      }}

      .docs-dot[data-active="true"] {{
        background: var(--docs-success);
        opacity: 1;
      }}

      .docs-credentials {{
        border-top: 1px solid var(--docs-border);
        padding: 12px 20px 14px;
      }}

      .docs-credentials[hidden] {{
        display: none;
      }}

      .docs-credentials__form {{
        display: flex;
        flex-wrap: wrap;
        align-items: flex-end;
        gap: 10px 14px;
      }}

      .docs-field {{
        display: flex;
        flex-direction: column;
        gap: 4px;
        flex: 1 1 240px;
        min-width: 200px;
      }}

      .docs-field__label {{
        font-size: 12px;
        font-weight: 600;
        color: var(--docs-muted);
      }}

      .docs-field__input {{
        min-height: 36px;
        padding: 6px 12px;
        border: 1px solid var(--docs-border);
        border-radius: 8px;
        background: var(--docs-input-bg);
        color: var(--docs-fg);
        font: inherit;
        font-size: 13px;
      }}

      .docs-credentials__buttons {{
        display: flex;
        align-items: center;
        gap: 8px;
      }}

      .docs-credentials__status {{
        font-size: 12px;
        color: var(--docs-muted);
        margin-top: 8px;
      }}

      #scalar-app {{
        min-height: calc(100vh - 64px);
      }}

      :root[data-theme="dark"] #scalar-app,
      body.dark-mode #scalar-app {{
        --scalar-background-1: #090d14;
        --scalar-background-2: #0f1623;
        --scalar-background-3: #162033;
        --scalar-color-1: #e5edf7;
        --scalar-color-2: #cbd5e1;
        --scalar-color-3: #94a3b8;
        --scalar-border-color: rgba(148, 163, 184, 0.18);
        --scalar-sidebar-background-1: #090d14;
        --scalar-sidebar-color-1: #e5edf7;
        --scalar-sidebar-color-2: #94a3b8;
        --scalar-sidebar-border-color: rgba(148, 163, 184, 0.18);
        background: var(--docs-bg);
        color: var(--docs-fg);
      }}

      .docs-fallback {{
        max-width: 680px;
        margin: 48px auto;
        padding: 24px;
        border: 1px solid var(--docs-border);
        border-radius: 12px;
        background: var(--docs-panel);
      }}
    </style>
    <script{nonce_attr}>
      (() => {{
        const DOCS_CONFIG = {embedded_config_json};
        const STORAGE_KEYS = {{
          theme: DOCS_CONFIG.storagePrefix + ":theme",
          apiKey: DOCS_CONFIG.storagePrefix + ":api-key",
          bearerToken: DOCS_CONFIG.storagePrefix + ":bearer-token",
        }};
        const VALID_THEMES = ["system", "light", "dark"];
        const systemThemeQuery = window.matchMedia("(prefers-color-scheme: dark)");

        const memoryStore = new Map();

        const storage = {{
          get(key) {{
            try {{
              const val = window.localStorage.getItem(key);
              if (val !== null) {{
                return val;
              }}
            }} catch {{}}
            return memoryStore.has(key) ? memoryStore.get(key) : null;
          }},
          set(key, value) {{
            if (value) {{
              memoryStore.set(key, value);
            }} else {{
              memoryStore.delete(key);
            }}
            try {{
              if (value) {{
                window.localStorage.setItem(key, value);
              }} else {{
                window.localStorage.removeItem(key);
              }}
              return true;
            }} catch {{
              return false;
            }}
          }},
        }};

        const readInitialThemePreference = () => {{
          const stored = storage.get(STORAGE_KEYS.theme);
          if (stored && VALID_THEMES.includes(stored)) {{
            return stored;
          }}
          return VALID_THEMES.includes(DOCS_CONFIG.defaultTheme)
            ? DOCS_CONFIG.defaultTheme
            : "system";
        }};

        let currentThemePreference = readInitialThemePreference();

        const getThemePreference = () => currentThemePreference;

        const setThemePreference = (theme) => {{
          const normalized = VALID_THEMES.includes(theme) ? theme : "system";
          currentThemePreference = normalized;
          return storage.set(STORAGE_KEYS.theme, normalized);
        }};

        const resolveTheme = (theme) =>
          theme === "system"
            ? (systemThemeQuery.matches ? "dark" : "light")
            : (theme === "dark" ? "dark" : "light");

        const applyDocumentTheme = (theme) => {{
          const resolved = resolveTheme(theme);
          const isDark = resolved === "dark";
          document.documentElement.dataset.theme = resolved;
          document.documentElement.classList.toggle("dark", isDark);
          document.documentElement.classList.toggle("dark-mode", isDark);
          document.documentElement.classList.toggle("light-mode", !isDark);
          if (document.body) {{
            document.body.classList.toggle("dark-mode", isDark);
            document.body.classList.toggle("light-mode", !isDark);
          }}
          const appEl = document.getElementById("scalar-app");
          if (appEl) {{
            appEl.classList.toggle("dark-mode", isDark);
            appEl.classList.toggle("light-mode", !isDark);
          }}
          storage.set("colorMode", resolved);
          return resolved;
        }};

        applyDocumentTheme(getThemePreference());

        window.__LARAVEL_OPENAPI_DOCS__ = {{
          config: DOCS_CONFIG,
          keys: STORAGE_KEYS,
          themes: VALID_THEMES,
          storage,
          systemThemeQuery,
          getThemePreference,
          setThemePreference,
          resolveTheme,
          applyDocumentTheme,
        }};
      }})();
    </script>
  </head>
  <body>
    <header class="docs-header">
      <div class="docs-toolbar">
        <div class="docs-toolbar__brand">
          <div class="docs-toolbar__title">{escaped_title}</div>
          {subtitle_markup}
        </div>
        <div class="docs-toolbar__actions">
          <button id="credentials-toggle" class="docs-btn" type="button" aria-expanded="false" aria-controls="credentials-panel">
            <span id="credentials-dot" class="docs-dot" data-active="false"></span>
            <span id="credentials-toggle-label">Auth</span>
          </button>
          <a class="docs-btn" href="{escaped_spec_url}" target="_blank" rel="noopener noreferrer">OpenAPI JSON</a>
          <button id="theme-toggle" class="docs-btn" type="button">Theme: system</button>
        </div>
      </div>
      <section id="credentials-panel" class="docs-credentials" hidden>
        <form id="credentials-form" class="docs-credentials__form" autocomplete="off">
          <label class="docs-field">
            <span class="docs-field__label">API Key ({escaped_api_key_header})</span>
            <input id="api-key-input" class="docs-field__input" type="password" placeholder="Saved locally and attached as {escaped_api_key_header}" autocomplete="off" spellcheck="false" />
          </label>
          <label class="docs-field">
            <span class="docs-field__label">Bearer Token (Authorization)</span>
            <input id="bearer-token-input" class="docs-field__input" type="password" placeholder="Saved locally and attached as Authorization: Bearer ..." autocomplete="off" spellcheck="false" />
          </label>
          <div class="docs-credentials__buttons">
            <button id="credentials-save" class="docs-btn docs-btn--primary" type="submit">Save</button>
            <button id="credentials-clear" class="docs-btn" type="button">Clear</button>
          </div>
        </form>
        <div id="credentials-status" class="docs-credentials__status"></div>
      </section>
    </header>
    <main id="scalar-app"></main>
    <script src="{escaped_scalar_url}"{nonce_attr}></script>
    <script{nonce_attr}>
      (() => {{
        const runtime = window.__LARAVEL_OPENAPI_DOCS__;
        if (!runtime) {{
          return;
        }}

        const {{
          config,
          keys,
          themes,
          storage,
          systemThemeQuery,
          getThemePreference,
          setThemePreference,
          resolveTheme,
          applyDocumentTheme,
        }} = runtime;

        const themeButton = document.getElementById("theme-toggle");
        const credsToggle = document.getElementById("credentials-toggle");
        const credsPanel = document.getElementById("credentials-panel");
        const credsForm = document.getElementById("credentials-form");
        const credsDot = document.getElementById("credentials-dot");
        const credsLabel = document.getElementById("credentials-toggle-label");
        const credsStatus = document.getElementById("credentials-status");
        const apiKeyInput = document.getElementById("api-key-input");
        const bearerInput = document.getElementById("bearer-token-input");
        const clearButton = document.getElementById("credentials-clear");

        let scalarInstance = null;

        const formatBearer = (token) =>
          /^bearer\s+/i.test(token) ? token : "Bearer " + token;

        const buildScalarConfig = (resolvedTheme) => {{
          const allowedOrigins = new Set([
            window.location.origin,
            ...(Array.isArray(config.allowedOrigins) ? config.allowedOrigins : []),
          ]);
          const scalarConfig = {{
            darkMode: resolvedTheme === "dark",
            forceDarkModeState: resolvedTheme,
            hideDarkModeToggle: true,
            hideClientButton: true,
            showDeveloperTools: "never",
            proxyUrl: "",
            persistAuth: true,
            onBeforeRequest({{ request }}) {{
              const savedApiKey = (storage.get(keys.apiKey) || "").trim();
              const savedBearer = (storage.get(keys.bearerToken) || "").trim();
              if (request && request.headers) {{
                let targetOrigin = null;
                try {{
                  if (typeof request.url === "string" && request.url.length > 0) {{
                    targetOrigin = new URL(request.url, window.location.href).origin;
                  }}
                }} catch {{
                  targetOrigin = null;
                }}
                if (targetOrigin && allowedOrigins.has(targetOrigin)) {{
                  if (savedApiKey && !request.headers.get(config.apiKeyHeader)) {{
                    request.headers.set(config.apiKeyHeader, savedApiKey);
                  }}
                  if (savedBearer && !request.headers.get("authorization")) {{
                    request.headers.set("authorization", formatBearer(savedBearer));
                  }}
                }}
              }}
              return {{ request }};
            }},
          }};

          if (config.inlineSpec !== null) {{
            scalarConfig.content = config.inlineSpec;
          }} else {{
            scalarConfig.url = config.specUrl;
          }}

          return scalarConfig;
        }};

        const syncScalar = (resolvedTheme) => {{
          if (scalarInstance && typeof scalarInstance.updateConfiguration === "function") {{
            scalarInstance.updateConfiguration(buildScalarConfig(resolvedTheme));
          }}
        }};

        const syncThemeUi = () => {{
          const pref = getThemePreference();
          const resolved = applyDocumentTheme(pref);
          if (themeButton) {{
            themeButton.textContent =
              pref === "system"
                ? "Theme: system (" + resolved + ")"
                : "Theme: " + pref;
          }}
          syncScalar(resolved);
        }};

        const syncCredentialsUi = (statusMessage) => {{
          const savedApiKey = (storage.get(keys.apiKey) || "").trim();
          const savedBearer = (storage.get(keys.bearerToken) || "").trim();
          const activeParts = [];
          if (savedApiKey) {{
            activeParts.push(config.apiKeyHeader);
          }}
          if (savedBearer) {{
            activeParts.push("Bearer");
          }}
          if (credsDot) {{
            credsDot.dataset.active = activeParts.length > 0 ? "true" : "false";
          }}
          if (credsLabel) {{
            credsLabel.textContent =
              activeParts.length > 0
                ? "Auth (" + activeParts.join(" + ") + ")"
                : "Auth";
          }}
          if (credsStatus) {{
            if (statusMessage) {{
              credsStatus.textContent = statusMessage;
            }} else if (activeParts.length > 0) {{
              credsStatus.textContent =
                "Stored in browser localStorage and auto-attached to Try It requests: " +
                activeParts.join(", ") +
                ".";
            }} else {{
              credsStatus.textContent =
                "Optional: credentials saved here stay in your browser localStorage and are attached automatically to Try It requests.";
            }}
          }}
        }};

        if (apiKeyInput) {{
          apiKeyInput.value = storage.get(keys.apiKey) || "";
        }}
        if (bearerInput) {{
          bearerInput.value = storage.get(keys.bearerToken) || "";
        }}

        if (themeButton) {{
          themeButton.addEventListener("click", () => {{
            const current = getThemePreference();
            const next = themes[(themes.indexOf(current) + 1) % themes.length];
            setThemePreference(next);
            syncThemeUi();
          }});
        }}

        if (typeof systemThemeQuery.addEventListener === "function") {{
          systemThemeQuery.addEventListener("change", () => {{
            if (getThemePreference() === "system") {{
              syncThemeUi();
            }}
          }});
        }}

        if (credsToggle && credsPanel) {{
          credsToggle.addEventListener("click", () => {{
            const willOpen = credsPanel.hidden;
            credsPanel.hidden = !willOpen;
            credsToggle.setAttribute("aria-expanded", willOpen ? "true" : "false");
          }});
        }}

        if (credsForm) {{
          credsForm.addEventListener("submit", (event) => {{
            event.preventDefault();
            const nextApiKey = apiKeyInput ? apiKeyInput.value.trim() : "";
            const nextBearer = bearerInput ? bearerInput.value.trim() : "";
            storage.set(keys.apiKey, nextApiKey);
            storage.set(keys.bearerToken, nextBearer);
            syncCredentialsUi("Saved credentials to browser localStorage.");
            syncScalar(resolveTheme(getThemePreference()));
          }});
        }}

        if (clearButton) {{
          clearButton.addEventListener("click", () => {{
            storage.set(keys.apiKey, "");
            storage.set(keys.bearerToken, "");
            if (apiKeyInput) {{
              apiKeyInput.value = "";
            }}
            if (bearerInput) {{
              bearerInput.value = "";
            }}
            syncCredentialsUi("Cleared saved credentials.");
            syncScalar(resolveTheme(getThemePreference()));
          }});
        }}

        syncThemeUi();
        syncCredentialsUi();

        const renderFallback = () => {{
          const container = document.getElementById("scalar-app");
          if (!container) {{
            return;
          }}
          container.replaceChildren();
          const box = document.createElement("div");
          box.className = "docs-fallback";
          const heading = document.createElement("h2");
          heading.textContent = "Interactive API docs failed to load";
          const msg = document.createElement("p");
          msg.textContent =
            "Scalar API Reference script could not be loaded. You can still inspect the raw OpenAPI 3.1 JSON specification directly.";
          const link = document.createElement("a");
          link.className = "docs-btn";
          link.href = config.specUrl;
          link.textContent = "Open " + config.specUrl;
          box.appendChild(heading);
          box.appendChild(msg);
          box.appendChild(link);
          container.appendChild(box);
        }};

        const resolvedTheme = resolveTheme(getThemePreference());
        if (window.Scalar && typeof window.Scalar.createApiReference === "function") {{
          try {{
            scalarInstance = window.Scalar.createApiReference(
              "#scalar-app",
              buildScalarConfig(resolvedTheme)
            );
            applyDocumentTheme(getThemePreference());
            requestAnimationFrame(() => applyDocumentTheme(getThemePreference()));
          }} catch {{
            scalarInstance = null;
            renderFallback();
          }}
        }} else {{
          renderFallback();
        }}
      }})();
    </script>
  </body>
</html>
"##
    )
}

/// Escapes HTML text and attribute metacharacters (`&`, `<`, `>`, `"`, `'`).
#[must_use]
pub fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Serializes `value` to JSON safe for embedding inside an inline HTML `<script>` block.
///
/// Escapes `<` (`\u003c`), `>` (`\u003e`), `&` (`\u0026`), U+2028 (`\u2028`), and U+2029
/// (`\u2029`) so untrusted values cannot break out of `<script>` tags (`</script>`), open HTML
/// comments (`<!--`), or break JS line parsing.
pub fn safe_json_for_script<T: Serialize>(value: &T) -> Result<String, OpenApiError> {
    let raw = serde_json::to_string(value)?;
    let mut escaped = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '<' => escaped.push_str("\\u003c"),
            '>' => escaped.push_str("\\u003e"),
            '&' => escaped.push_str("\\u0026"),
            '\u{2028}' => escaped.push_str("\\u2028"),
            '\u{2029}' => escaped.push_str("\\u2029"),
            _ => escaped.push(ch),
        }
    }
    Ok(escaped)
}

fn resolve_subtitle(config: &OpenApiConfig) -> String {
    config.subtitle.trim().to_owned()
}

fn normalize_nonce(nonce: Option<&str>) -> Option<String> {
    nonce
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.bytes().any(|b| b.is_ascii_control()))
        .map(ToOwned::to_owned)
}

pub(crate) fn trusted_origins_for_source(source: DocsSource<'_>) -> Vec<String> {
    match source {
        DocsSource::Spec(spec) => extract_trusted_server_origins(spec),
        DocsSource::Title(_) => Vec::new(),
    }
}

fn extract_trusted_server_origins(spec: &OpenApiSpec) -> Vec<String> {
    let mut origins = Vec::new();
    for server in &spec.servers {
        if let Some(origin) = normalize_trusted_origin(&server.url)
            && !origins.contains(&origin)
        {
            origins.push(origin);
        }
    }
    origins
}

fn normalize_trusted_origin(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|b| b.is_ascii_control()) {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    let allowed_scheme = match parsed.scheme() {
        "https" => parsed.host().is_some(),
        "http" => match parsed.host() {
            Some(Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        },
        _ => false,
    };
    if !allowed_scheme {
        return None;
    }
    let origin = parsed.origin().ascii_serialization();
    (origin != "null").then_some(origin)
}
