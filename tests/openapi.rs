use laravel::config::Section;
use laravel::http::{Middleware, Next, Request, Response};
use laravel::testing::prelude::*;
use laravel_rust_openapi::{
    Contact, CspNonce, DEFAULT_SCALAR_CDN_URL, DocsRenderOptions, DocsTheme, HttpMethod, License,
    OPENAPI_VERSION, OpenApiConfig, OpenApiError, OpenApiRegistry, OpenApiServiceProvider,
    OpenApiSpec, Operation, Parameter, PathItem, ResponseSpec, SecurityScheme, Server, Tag,
    docs_response, html_escape, render_docs_html, safe_json_for_script, schema, spec_response,
};
use serde_json::{Value, json};

fn sample_spec() -> OpenApiSpec {
    OpenApiSpec::builder("Zero To Shipped API", "2.1.0")
        .summary("REST API for Zero To Shipped")
        .description("Full-stack SaaS REST API supporting API keys and Bearer tokens.")
        .terms_of_service("https://zerotoshipped.com/terms")
        .contact(
            Contact::new()
                .name("Kitze")
                .url("https://kitze.io")
                .email("kitze@kitze.io"),
        )
        .license(License::mit())
        .server(Server::new("https://api.zerotoshipped.com").description("Production"))
        .server(Server::new("http://localhost:8000").description("Local dev"))
        .tag(Tag::new("Projects").description("Project management"))
        .tag(Tag::new("Health").description("Service health"))
        .security_scheme(
            "apiKeyAuth",
            SecurityScheme::api_key_header("x-api-key").description("Workspace API key"),
        )
        .security_scheme(
            "bearerAuth",
            SecurityScheme::bearer(Some("JWT")).description("Session bearer token"),
        )
        .security_scheme("queryKey", SecurityScheme::api_key_query("api_key"))
        .security_scheme(
            "oauth2",
            SecurityScheme::oauth2_authorization_code(
                "https://auth.example.com/oauth/authorize",
                "https://auth.example.com/oauth/token",
                [
                    ("projects:read", "Read projects"),
                    ("projects:write", "Modify projects"),
                ],
            ),
        )
        .security("apiKeyAuth", [] as [&str; 0])
        .schema(
            "Project",
            schema::object(
                [
                    ("id", schema::string_format("uuid")),
                    (
                        "name",
                        schema::with_description(schema::string(), "Project name"),
                    ),
                    ("description", schema::nullable(schema::string())),
                    ("status", schema::enum_strings(["active", "archived"])),
                    ("stars", schema::integer_format("int64")),
                    ("rating", schema::number()),
                    ("public", schema::boolean()),
                    ("tags", schema::array(schema::string())),
                    (
                        "owner",
                        schema::nullable(schema::reference("#/components/schemas/Owner")),
                    ),
                ],
                ["id", "name", "status"],
            ),
        )
        .schema(
            "Owner",
            schema::object(
                [
                    ("id", schema::string()),
                    ("email", schema::string_format("email")),
                ],
                ["id"],
            ),
        )
        .get(
            "/api/v1/projects",
            Operation::new()
                .summary("List projects")
                .description("Returns paginated projects for the caller.")
                .operation_id("listProjects")
                .tag("Projects")
                .parameter(
                    Parameter::query("limit", schema::integer(), false)
                        .description("Max items to return")
                        .example(json!(25)),
                )
                .parameter(Parameter::header("x-request-id", schema::string(), false))
                .json_response(
                    200,
                    "Paginated project list",
                    schema::array(schema::schema_ref("Project")),
                ),
        )
        .post(
            "/api/v1/projects",
            Operation::new()
                .summary("Create project")
                .operation_id("createProject")
                .tag("Projects")
                .security("bearerAuth", ["projects:write"])
                .json_request_body(schema::object([("name", schema::string())], ["name"]), true)
                .json_response(201, "Created project", schema::schema_ref("Project"))
                .response(422, ResponseSpec::new("Validation failed")),
        )
        .path(
            "/api/v1/projects/{id}",
            PathItem::new()
                .get(
                    Operation::new()
                        .summary("Get project")
                        .parameter(Parameter::path("id", schema::string_format("uuid")))
                        .json_response(200, "Project details", schema::schema_ref("Project")),
                )
                .delete(
                    Operation::new()
                        .summary("Delete project")
                        .parameter(Parameter::path("id", schema::string_format("uuid")))
                        .deprecated(true)
                        .response(204, ResponseSpec::new("Deleted")),
                ),
        )
        .get(
            "/api/v1/health",
            Operation::new()
                .summary("Health check")
                .tag("Health")
                .no_security()
                .json_response(
                    200,
                    "OK",
                    schema::object([("ok", schema::boolean())], ["ok"]),
                ),
        )
        .build()
}

struct TestCspNonceMiddleware(&'static str);

impl Middleware for TestCspNonceMiddleware {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        request.extensions_mut().insert(CspNonce::new(self.0));
        Ok(next.run(request).await)
    }
}

fn create_default_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(OpenApiServiceProvider::with_spec(sample_spec()));
        })
        .with_envs([("APP_NAME", "Zero To Shipped"), ("OPENAPI_ENABLED", "true")])
        .create()
}

fn create_nonce_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(OpenApiServiceProvider::with_spec(sample_spec()));
        })
        .with_middleware(|middleware, _| {
            middleware.append(TestCspNonceMiddleware("nonce-test-9f8e7d6c"));
        })
        .with_envs([
            ("OPENAPI_ENABLED", "true"),
            ("OPENAPI_SCALAR_CDN_URL", "/assets/scalar.js"),
            ("OPENAPI_DEFAULT_THEME", "dark"),
            ("OPENAPI_API_KEY_HEADER", "X-Custom-Key"),
            ("OPENAPI_STORAGE_PREFIX", "zts-docs"),
        ])
        .create()
}

fn create_disabled_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(OpenApiServiceProvider::with_spec(sample_spec()));
        })
        .with_envs([("OPENAPI_ENABLED", "false")])
        .create()
}

fn create_dynamic_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(OpenApiServiceProvider::new());
        })
        .with_envs([("APP_NAME", "Dynamic App"), ("OPENAPI_ENABLED", "true")])
        .create()
}

fn create_bad_cdn_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(OpenApiServiceProvider::with_spec(sample_spec()));
        })
        .with_envs([
            ("OPENAPI_ENABLED", "true"),
            ("OPENAPI_SCALAR_CDN_URL", "javascript:alert(1)"),
        ])
        .create()
}

fn mobile_spec() -> OpenApiSpec {
    OpenApiSpec::builder("gifs.so mobile API", "1.0.0")
        .description("First-party mobile API using Bearer tokens.")
        .server(Server::new("https://gifs.so/api/mobile/v1"))
        .security_scheme("mobileSession", SecurityScheme::bearer(Some("gms_")))
        .security("mobileSession", [] as [&str; 0])
        .get(
            "/me",
            Operation::new()
                .summary("Current mobile session user")
                .json_response(
                    200,
                    "Current user",
                    schema::object([("id", schema::string())], ["id"]),
                ),
        )
        .build()
}

async fn mobile_spec_handler() -> laravel::Result<Response> {
    spec_response(&mobile_spec())
}

async fn mobile_docs_handler(
    config: Section<OpenApiConfig>,
    request: Request,
) -> laravel::Result<Response> {
    let mut cfg = (*config).clone();
    cfg.spec_path = "/api/mobile/openapi.json".to_owned();
    cfg.subtitle = "Mobile API Reference".to_owned();
    cfg.allow_inline_spec = true;
    let nonce = request.extension::<CspNonce>().map(CspNonce::as_str);
    docs_response(&mobile_spec(), &cfg, nonce)
}

fn create_multi_spec_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(OpenApiServiceProvider::with_spec(sample_spec()));
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.get("/api/mobile/openapi.json", mobile_spec_handler);
                route.get("/api/mobile/docs", mobile_docs_handler);
            });
        })
        .with_envs([("OPENAPI_ENABLED", "true")])
        .create()
}

#[test]
fn openapi_3_1_builder_serialization_schemas_and_roundtrip() {
    let spec = sample_spec();
    spec.validate().expect("sample spec should be valid");

    let compact = spec.to_json().expect("compact JSON");
    let pretty = spec.to_pretty_json().expect("pretty JSON");
    assert!(pretty.contains('\n'));

    let parsed: Value = serde_json::from_str(&compact).expect("valid JSON");
    assert_eq!(parsed["openapi"], OPENAPI_VERSION);
    assert_eq!(parsed["info"]["title"], "Zero To Shipped API");
    assert_eq!(parsed["info"]["version"], "2.1.0");
    assert_eq!(parsed["info"]["contact"]["email"], "kitze@kitze.io");
    assert_eq!(parsed["info"]["license"]["identifier"], "MIT");
    assert_eq!(parsed["servers"][0]["url"], "https://api.zerotoshipped.com");
    assert_eq!(parsed["tags"][0]["name"], "Projects");

    // Verify OpenAPI 3.1 nullable type array and nullable $ref anyOf.
    assert_eq!(
        parsed["components"]["schemas"]["Project"]["properties"]["description"]["type"],
        json!(["string", "null"])
    );
    assert_eq!(
        parsed["components"]["schemas"]["Project"]["properties"]["owner"],
        json!({
            "anyOf": [
                { "$ref": "#/components/schemas/Owner" },
                { "type": "null" }
            ]
        })
    );
    assert_eq!(
        parsed["components"]["schemas"]["Project"]["properties"]["status"],
        json!({ "type": "string", "enum": ["active", "archived"] })
    );

    // Verify idempotent nullable on already-nullable schema.
    let double_null = schema::nullable(schema::nullable(schema::integer()));
    assert_eq!(double_null["type"], json!(["integer", "null"]));

    // Verify security schemes.
    assert_eq!(
        parsed["components"]["securitySchemes"]["apiKeyAuth"]["type"],
        "apiKey"
    );
    assert_eq!(
        parsed["components"]["securitySchemes"]["apiKeyAuth"]["in"],
        "header"
    );
    assert_eq!(
        parsed["components"]["securitySchemes"]["apiKeyAuth"]["name"],
        "x-api-key"
    );
    assert_eq!(
        parsed["components"]["securitySchemes"]["bearerAuth"]["type"],
        "http"
    );
    assert_eq!(
        parsed["components"]["securitySchemes"]["bearerAuth"]["scheme"],
        "bearer"
    );
    assert_eq!(
        parsed["components"]["securitySchemes"]["bearerAuth"]["bearerFormat"],
        "JWT"
    );
    assert_eq!(
        parsed["components"]["securitySchemes"]["queryKey"]["in"],
        "query"
    );
    assert_eq!(
        parsed["components"]["securitySchemes"]["oauth2"]["type"],
        "oauth2"
    );
    assert_eq!(
        parsed["components"]["securitySchemes"]["oauth2"]["flows"]["authorizationCode"]["tokenUrl"],
        "https://auth.example.com/oauth/token"
    );

    // Verify merged GET + POST on the same path, deprecated flag, and explicit no_security.
    assert!(parsed["paths"]["/api/v1/projects"]["get"].is_object());
    assert!(parsed["paths"]["/api/v1/projects"]["post"].is_object());
    assert_eq!(
        parsed["paths"]["/api/v1/projects/{id}"]["delete"]["deprecated"],
        json!(true)
    );
    assert_eq!(
        parsed["paths"]["/api/v1/health"]["get"]["security"],
        json!([])
    );

    // Full Deserialize round-trip preserves exact equality.
    let roundtrip: OpenApiSpec = serde_json::from_str(&compact).expect("deserialize roundtrip");
    assert_eq!(roundtrip, spec);
}

#[test]
fn openapi_validation_catches_invalid_specs() {
    let empty_title = OpenApiSpec::new("   ", "1.0.0");
    assert!(matches!(
        empty_title.validate(),
        Err(OpenApiError::EmptyTitle)
    ));

    let empty_version = OpenApiSpec::new("My API", "");
    assert!(matches!(
        empty_version.validate(),
        Err(OpenApiError::EmptyVersion)
    ));

    let mut wrong_openapi = OpenApiSpec::new("My API", "1.0.0");
    wrong_openapi.openapi = "3.0.3".to_owned();
    assert!(matches!(
        wrong_openapi.validate(),
        Err(OpenApiError::InvalidVersion { .. })
    ));

    let bad_path = OpenApiSpec::new("My API", "1.0.0").get("users", Operation::new());
    assert!(matches!(
        bad_path.validate(),
        Err(OpenApiError::InvalidPath { .. })
    ));

    let whitespace_path = OpenApiSpec::new("My API", "1.0.0").get("/users list", Operation::new());
    assert!(matches!(
        whitespace_path.validate(),
        Err(OpenApiError::InvalidPath { .. })
    ));

    let empty_scheme_name =
        OpenApiSpec::new("My API", "1.0.0").security_scheme("", SecurityScheme::bearer(None));
    assert!(matches!(
        empty_scheme_name.validate(),
        Err(OpenApiError::EmptySecuritySchemeName)
    ));

    let empty_key_header = OpenApiSpec::new("My API", "1.0.0")
        .security_scheme("apiKey", SecurityScheme::api_key_header("  "));
    assert!(matches!(
        empty_key_header.validate(),
        Err(OpenApiError::InvalidSecurityScheme { .. })
    ));

    let empty_schema_name = OpenApiSpec::new("My API", "1.0.0").schema(" ", schema::string());
    assert!(matches!(
        empty_schema_name.validate(),
        Err(OpenApiError::EmptySchemaName)
    ));

    let empty_server = OpenApiSpec::new("My API", "1.0.0").server(Server::new(""));
    assert!(matches!(
        empty_server.validate(),
        Err(OpenApiError::EmptyServerUrl)
    ));
}

#[test]
fn config_url_validation_and_redacted_debug() {
    let mut cfg = OpenApiConfig::new();
    assert_eq!(
        cfg.validated_scalar_cdn_url().unwrap(),
        DEFAULT_SCALAR_CDN_URL
    );

    // Self-hosted relative paths are accepted.
    cfg.scalar_cdn_url = "/assets/scalar.js".to_owned();
    assert_eq!(cfg.validated_scalar_cdn_url().unwrap(), "/assets/scalar.js");

    cfg.scalar_cdn_url = "/vendor/scalar/api-reference.min.js".to_owned();
    assert_eq!(
        cfg.validated_scalar_cdn_url().unwrap(),
        "/vendor/scalar/api-reference.min.js"
    );

    // Custom https:// URLs are accepted.
    cfg.scalar_cdn_url = "https://static.example.com/scalar.js".to_owned();
    assert_eq!(
        cfg.validated_scalar_cdn_url().unwrap(),
        "https://static.example.com/scalar.js"
    );

    // Dangerous or insecure URLs are rejected.
    for bad in [
        "javascript:alert(1)",
        "JAVASCRIPT:alert(1)",
        "data:text/javascript,alert(1)",
        "http://cdn.example.com/scalar.js",
        "//evil.example.com/scalar.js",
        "/../secret.js",
        "https://user:pass@cdn.example.com/scalar.js",
        "https://cdn.example.com/scalar.js\" onclick=\"alert(1)",
        "",
    ] {
        cfg.scalar_cdn_url = bad.to_owned();
        assert!(
            cfg.validated_scalar_cdn_url().is_err(),
            "expected '{bad}' to be rejected"
        );
    }

    // Debug output redacts CspNonce and sanitizes URL query strings / credentials.
    let nonce = CspNonce::new("super-secret-csp-nonce");
    let nonce_dbg = format!("{nonce:?}");
    assert!(!nonce_dbg.contains("super-secret-csp-nonce"));
    assert!(nonce_dbg.contains("[REDACTED]"));

    cfg.scalar_cdn_url = "https://cdn.example.com/scalar.js?token=secret_query".to_owned();
    let cfg_dbg = format!("{cfg:?}");
    assert!(!cfg_dbg.contains("secret_query"));
    assert!(cfg_dbg.contains("[REDACTED]"));

    let opts = DocsRenderOptions::from_config("API", &cfg).nonce(Some("another-secret-nonce"));
    let opts_dbg = format!("{opts:?}");
    assert!(!opts_dbg.contains("another-secret-nonce"));
    assert!(opts_dbg.contains("[REDACTED]"));
}

#[test]
fn xss_and_script_breakout_payloads_are_neutralized() {
    let malicious_title = "</script><script>alert(1)</script>";
    let malicious_subtitle = r#"<img src=x onerror="alert(2)">"#;
    let malicious_nonce = r#"abc" onload="alert(3)"#;

    let mut spec = OpenApiSpec::builder(malicious_title, "1.0.0")
        .description(
            "Line sep \u{2028} para sep \u{2029} <!-- </script><script>evil()</script> -->",
        )
        .build();
    spec = spec.get(
        "/api/test",
        Operation::new().summary("<b>bold</b> & </script>"),
    );

    let mut cfg = OpenApiConfig::new();
    cfg.subtitle = malicious_subtitle.to_owned();
    cfg.allow_inline_spec = true;

    let html = render_docs_html(&spec, &cfg, Some(malicious_nonce));

    // Zero script breakout or injected raw HTML.
    assert!(!html.contains("</script><script>"));
    assert!(!html.contains("<script>alert(1)</script>"));
    assert!(!html.contains("<script>evil()</script>"));
    assert!(!html.contains("<img src=x"));
    assert!(!html.contains(r#"onload="alert(3)""#));
    assert!(!html.contains('\u{2028}'));
    assert!(!html.contains('\u{2029}'));

    // Escaped title appears in HTML and escaped JSON in script block.
    assert!(html.contains("&lt;/script&gt;&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains(r"\u003c/script\u003e\u003cscript\u003e"));

    // Only our 3 controlled <script tags exist in the entire document.
    assert_eq!(html.matches("<script").count(), 3);
    assert_eq!(html.matches("</script>").count(), 3);

    // Direct render_docs_html with an unsafe javascript: URL falls back safely to default CDN.
    let mut unsafe_cfg = OpenApiConfig::new();
    unsafe_cfg.scalar_cdn_url = "javascript:alert(1)".to_owned();
    let fallback_html = render_docs_html("Safe Title", &unsafe_cfg, None);
    assert!(!fallback_html.contains("javascript:alert(1)"));
    assert!(fallback_html.contains(DEFAULT_SCALAR_CDN_URL));

    // safe_json_for_script round-trips cleanly back to the exact original string.
    let encoded = safe_json_for_script(&malicious_title).expect("safe json");
    assert!(!encoded.contains('<'));
    assert!(!encoded.contains('>'));
    let decoded: String = serde_json::from_str(&encoded).expect("valid JSON");
    assert_eq!(decoded, malicious_title);
}

#[laravel::test(app = create_default_app)]
async fn default_endpoints_serve_openapi_json_and_scalar_html(
    app: Application,
) -> laravel::Result<()> {
    // 1. GET /api/openapi.json returns 200 valid JSON + safe headers.
    let spec_resp = app.get("/api/openapi.json").await;
    spec_resp.assert_ok();
    spec_resp.assert_header("content-type", "application/json; charset=utf-8");
    spec_resp.assert_header("x-content-type-options", "nosniff");
    spec_resp.assert_header("cache-control", "no-store");

    let json = spec_resp.json();
    assert_eq!(json["openapi"], "3.1.0");
    assert_eq!(json["info"]["title"], "Zero To Shipped API");
    assert!(json["paths"]["/api/v1/projects"]["get"].is_object());

    // 2. GET /api/docs returns 200 HTML with Scalar UI, theme toggle, localStorage auth, and headers.
    let docs_resp = app.get("/api/docs").await;
    docs_resp.assert_ok();
    docs_resp.assert_header("content-type", "text/html; charset=utf-8");
    docs_resp.assert_header("x-content-type-options", "nosniff");
    docs_resp.assert_header("referrer-policy", "same-origin");
    docs_resp.assert_header("cache-control", "no-store");

    let html = docs_resp.text();
    assert!(html.contains(DEFAULT_SCALAR_CDN_URL));
    assert!(html.contains("/api/openapi.json"));
    assert!(html.contains("Zero To Shipped API"));
    assert!(html.contains("Scalar.createApiReference"));
    assert!(html.contains("prefers-color-scheme: dark"));
    assert!(html.contains(r#"["system", "light", "dark"]"#));
    assert!(html.contains("x-api-key"));
    assert!(html.contains("Bearer"));
    assert!(html.contains("localStorage"));
    assert!(html.contains("onBeforeRequest"));
    // Without CspNonce middleware, no nonce attribute is emitted.
    assert!(!html.contains(" nonce=\""));

    Ok(())
}

#[laravel::test(app = create_nonce_app)]
async fn docs_handler_applies_csp_nonce_and_self_hosted_scalar_url(
    app: Application,
) -> laravel::Result<()> {
    let resp = app.get("/api/docs").await;
    resp.assert_ok();

    let html = resp.text();
    // Self-hosted Scalar script path and custom settings are reflected.
    assert!(
        html.contains(r#"<script src="/assets/scalar.js" nonce="nonce-test-9f8e7d6c"></script>"#)
    );
    assert!(html.contains(r#"<style nonce="nonce-test-9f8e7d6c">"#));
    assert!(html.contains(r#""defaultTheme":"dark""#));
    assert!(html.contains(r#""apiKeyHeader":"x-custom-key""#));
    assert!(html.contains(r#""storagePrefix":"zts-docs""#));

    // Every single <style> and <script> tag carries the CSP nonce.
    let total_script_tags = html.matches("<script").count();
    let total_style_tags = html.matches("<style").count();
    let total_nonce_attrs = html.matches(r#"nonce="nonce-test-9f8e7d6c""#).count();
    assert_eq!(total_script_tags, 3);
    assert_eq!(total_style_tags, 1);
    assert_eq!(total_nonce_attrs, total_script_tags + total_style_tags);

    // Zero inline style or event handler attributes for strict CSP compatibility.
    assert!(!html.contains(" onclick="));
    assert!(!html.contains(" style=\""));

    Ok(())
}

#[laravel::test(app = create_disabled_app)]
async fn disabled_openapi_returns_404_on_both_endpoints(app: Application) -> laravel::Result<()> {
    app.get("/api/openapi.json").await.assert_not_found();
    app.get("/api/docs").await.assert_not_found();

    let mut cfg = OpenApiConfig::new();
    cfg.enabled = false;
    assert!(docs_response("Disabled", &cfg, None).is_err());

    Ok(())
}

#[laravel::test(app = create_dynamic_app)]
async fn registry_supports_dynamic_mutations_and_app_name_fallback(
    app: Application,
) -> laravel::Result<()> {
    let registry = app.resolve::<OpenApiRegistry>().await;

    // Initial spec falls back to APP_NAME.
    let initial = app.get("/api/openapi.json").await;
    initial.assert_ok();
    assert_eq!(initial.json()["info"]["title"], "Dynamic App");

    // Mutate in place to register a new endpoint dynamically.
    registry.mutate(|spec| {
        spec.add_operation(
            HttpMethod::Get,
            "/api/v1/ping",
            Operation::new().summary("Ping").json_response(
                200,
                "Pong",
                schema::object([("pong", schema::boolean())], ["pong"]),
            ),
        );
    });

    let updated = app.get("/api/openapi.json").await;
    updated.assert_ok();
    assert_eq!(
        updated.json()["paths"]["/api/v1/ping"]["get"]["summary"],
        "Ping"
    );

    // Replace the entire spec with an empty title so docs falls back to APP_NAME.
    registry.set_spec(OpenApiSpec::new("", "2.0.0"));
    let docs = app.get("/api/docs").await;
    docs.assert_ok();
    assert!(docs.text().contains("<title>Dynamic App</title>"));

    Ok(())
}

#[laravel::test(app = create_bad_cdn_app)]
async fn invalid_scalar_cdn_url_fails_closed_in_http_handler(
    app: Application,
) -> laravel::Result<()> {
    let resp = app.get("/api/docs").await;
    resp.assert_server_error();
    assert!(!resp.text().contains("javascript:alert(1)"));
    Ok(())
}

#[laravel::test(app = create_multi_spec_app)]
async fn standalone_handlers_support_multiple_specs_in_one_app(
    app: Application,
) -> laravel::Result<()> {
    // Primary REST spec & docs.
    let rest_spec = app.get("/api/openapi.json").await;
    rest_spec.assert_ok();
    assert_eq!(rest_spec.json()["info"]["title"], "Zero To Shipped API");

    // Secondary mobile spec & docs mounted with spec_response / docs_response.
    let mobile_json = app.get("/api/mobile/openapi.json").await;
    mobile_json.assert_ok();
    assert_eq!(mobile_json.json()["info"]["title"], "gifs.so mobile API");
    assert_eq!(
        mobile_json.json()["components"]["securitySchemes"]["mobileSession"]["bearerFormat"],
        "gms_"
    );

    let mobile_html = app.get("/api/mobile/docs").await;
    mobile_html.assert_ok();
    let html = mobile_html.text();
    assert!(html.contains("gifs.so mobile API"));
    assert!(html.contains("Mobile API Reference"));
    assert!(html.contains("/api/mobile/openapi.json"));
    // Inline spec enabled for mobile docs embeds the spec object directly in DOCS_CONFIG.
    assert!(html.contains(r#""bearerFormat":"gms_""#));
    assert_eq!(DocsTheme::parse_lossy("DARK"), DocsTheme::Dark);
    assert_eq!(DocsTheme::parse_lossy("light"), DocsTheme::Light);
    assert_eq!(DocsTheme::parse_lossy("unknown"), DocsTheme::System);

    Ok(())
}

fn create_custom_paths_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(OpenApiServiceProvider::with_spec(sample_spec()));
        })
        .with_envs([
            ("OPENAPI_ENABLED", "true"),
            ("OPENAPI_DOCS_PATH", "/reference"),
            ("OPENAPI_SPEC_PATH", "/reference/schema.json"),
            ("OPENAPI_TITLE", "Explicit Override Title"),
            ("OPENAPI_SUBTITLE", "Custom Subtitle"),
        ])
        .create()
}

#[laravel::test(app = create_custom_paths_app)]
async fn custom_docs_and_spec_paths_and_title_override_work(
    app: Application,
) -> laravel::Result<()> {
    // Default paths are not mounted when overridden.
    app.get("/api/docs").await.assert_not_found();
    app.get("/api/openapi.json").await.assert_not_found();

    let spec_resp = app.get("/reference/schema.json").await;
    spec_resp.assert_ok();
    assert_eq!(spec_resp.json()["openapi"], "3.1.0");

    let docs_resp = app.get("/reference").await;
    docs_resp.assert_ok();
    let html = docs_resp.text();
    assert!(html.contains("<title>Explicit Override Title</title>"));
    assert!(html.contains("Custom Subtitle"));
    assert!(html.contains("/reference/schema.json"));

    Ok(())
}

#[test]
fn fluent_http_methods_extra_schemas_and_title_resolution() {
    let spec = OpenApiSpec::builder("All Methods API", "1.0.0")
        .security_scheme("basicAuth", SecurityScheme::http("basic", None))
        .security_scheme("sessionCookie", SecurityScheme::api_key_cookie("sid"))
        .schema(
            "Metadata",
            schema::map(schema::with_example(schema::string(), json!("val"))),
        )
        .schema(
            "EmptyObj",
            schema::object_optional([("note", schema::null())]),
        )
        .get(
            "/items",
            Operation::new().json_response(200, "ok", schema::array(schema::string())),
        )
        .post(
            "/items",
            Operation::new().response(201, ResponseSpec::new("created")),
        )
        .path(
            "/items/{id}",
            PathItem::new()
                .parameter(Parameter::path("id", schema::string()))
                .put(
                    Operation::new()
                        .parameter(Parameter::cookie("sid", schema::string(), false))
                        .response(200, ResponseSpec::new("updated")),
                )
                .patch(Operation::new().response("200", ResponseSpec::new("patched")))
                .delete(Operation::new().response(204, ResponseSpec::new("deleted"))),
        )
        .head(
            "/items",
            Operation::new().response(200, ResponseSpec::new("head")),
        )
        .options(
            "/items",
            Operation::new().response(204, ResponseSpec::new("options")),
        )
        .build_validated()
        .expect("validated spec");

    let json: Value = serde_json::from_str(&spec.to_json().unwrap()).unwrap();
    for method in ["get", "post", "head", "options"] {
        assert!(json["paths"]["/items"][method].is_object());
    }
    for method in ["put", "patch", "delete"] {
        assert!(json["paths"]["/items/{id}"][method].is_object());
    }
    assert_eq!(
        json["components"]["securitySchemes"]["basicAuth"]["scheme"],
        "basic"
    );
    assert_eq!(
        json["components"]["securitySchemes"]["sessionCookie"]["in"],
        "cookie"
    );
    assert_eq!(
        json["components"]["schemas"]["Metadata"]["additionalProperties"]["example"],
        "val"
    );
    assert!(
        json["components"]["schemas"]["EmptyObj"]
            .get("required")
            .is_none()
    );

    // Title precedence: OPENAPI_TITLE > spec title > APP_NAME > "API Reference".
    let mut cfg = OpenApiConfig::new();
    assert_eq!(
        cfg.resolve_title(Some("Spec Title"), Some("App Name")),
        "Spec Title"
    );
    assert_eq!(cfg.resolve_title(Some(""), Some("App Name")), "App Name");
    assert_eq!(cfg.resolve_title(None, None), "API Reference");
    cfg.title = "Config Title".to_owned();
    assert_eq!(
        cfg.resolve_title(Some("Spec Title"), Some("App Name")),
        "Config Title"
    );

    // html_escape handles all five HTML metacharacters.
    assert_eq!(
        html_escape(r#"<a href="x" title='y'>&</a>"#),
        "&lt;a href=&quot;x&quot; title=&#39;y&#39;&gt;&amp;&lt;/a&gt;"
    );

    // OpenApiRegistry Debug is readable and non-empty.
    let reg = OpenApiRegistry::new(spec);
    let dbg = format!("{reg:?}");
    assert!(dbg.contains("All Methods API"));
}

#[test]
fn nullable_wraps_enum_const_and_combinators_in_any_of_idempotently() {
    let nullable_enum = schema::nullable(schema::enum_strings(["active", "inactive"]));
    assert_eq!(
        nullable_enum,
        json!({
            "anyOf": [
                { "type": "string", "enum": ["active", "inactive"] },
                { "type": "null" }
            ]
        })
    );
    // Calling nullable twice on an enum does not double-nest anyOf.
    assert_eq!(schema::nullable(nullable_enum.clone()), nullable_enum);

    let nullable_const = schema::nullable(json!({ "type": "string", "const": "v1" }));
    assert_eq!(
        nullable_const,
        json!({
            "anyOf": [
                { "type": "string", "const": "v1" },
                { "type": "null" }
            ]
        })
    );

    // Simple typed schemas preserve the compact OpenAPI 3.1 type array form.
    assert_eq!(
        schema::nullable(schema::string()),
        json!({ "type": ["string", "null"] })
    );
}

#[test]
fn credential_injection_disables_scalar_proxy_and_restricts_origins() {
    let spec = OpenApiSpec::builder("Origin Scoped API", "1.0.0")
        .server(Server::new("https://api.example.com/v1"))
        .server(Server::new("http://localhost:8000"))
        .server(Server::new("http://insecure.example.com"))
        .server(Server::new("https://user:pass@cred.example.com"))
        .server(Server::new("/api/v1"))
        .build();

    let cfg = OpenApiConfig::new();
    let html = render_docs_html(&spec, &cfg, None);

    assert!(html.contains(r#"proxyUrl: """#));
    assert!(html.contains("allowedOrigins.has(targetOrigin)"));
    assert!(html.contains(r#""allowedOrigins":["https://api.example.com","http://localhost:8000"]"#));
    assert!(!html.contains("insecure.example.com"));
    assert!(!html.contains("cred.example.com"));

    // Title-only rendering emits no extra cross-origin allowlist entries (same-origin only).
    let title_html = render_docs_html("Same Origin Only", &cfg, None);
    assert!(title_html.contains(r#""allowedOrigins":[]"#));
}

#[test]
fn validation_errors_never_echo_raw_url_secrets() {
    let mut cfg = OpenApiConfig::new();
    cfg.scalar_cdn_url =
        "https://user:supersecret@cdn.example:badport/scalar.js?token=TOPSECRET".to_owned();
    let err = cfg.validated_scalar_cdn_url().unwrap_err().to_string();
    assert!(!err.contains("supersecret"));
    assert!(!err.contains("TOPSECRET"));

    cfg.scalar_cdn_url = "/../scalar.js?token=RELSECRET".to_owned();
    let rel_err = cfg.validated_scalar_cdn_url().unwrap_err().to_string();
    assert!(!rel_err.contains("RELSECRET"));
}

fn create_bad_secret_cdn_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(OpenApiServiceProvider::with_spec(sample_spec()));
        })
        .with_envs([
            ("OPENAPI_ENABLED", "true"),
            (
                "OPENAPI_SCALAR_CDN_URL",
                "https://user:supersecret@cdn.example:badport/scalar.js?token=TOPSECRET",
            ),
        ])
        .create()
}

#[laravel::test(app = create_bad_secret_cdn_app)]
async fn invalid_cdn_500_response_never_leaks_embedded_secrets(
    app: Application,
) -> laravel::Result<()> {
    let resp = app.get("/api/docs").await;
    resp.assert_server_error();
    let body = resp.text();
    assert!(!body.contains("supersecret"));
    assert!(!body.contains("TOPSECRET"));
    Ok(())
}

async fn custom_docs_override_handler() -> laravel::Result<Response> {
    Ok(Response::new("custom-docs"))
}

fn create_disabled_with_custom_docs_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(OpenApiServiceProvider::with_spec(sample_spec()));
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.get("/api/docs", custom_docs_override_handler);
            });
        })
        .with_envs([("OPENAPI_ENABLED", "false")])
        .create()
}

#[laravel::test(app = create_disabled_with_custom_docs_app)]
async fn disabled_openapi_does_not_mount_routes_so_app_can_reuse_paths(
    app: Application,
) -> laravel::Result<()> {
    let resp = app.get("/api/docs").await;
    resp.assert_ok();
    assert_eq!(resp.text(), "custom-docs");
    app.get("/api/openapi.json").await.assert_not_found();
    Ok(())
}

fn create_invalid_spec_path_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(OpenApiServiceProvider::with_spec(sample_spec()));
        })
        .with_envs([
            ("OPENAPI_ENABLED", "true"),
            ("OPENAPI_SPEC_PATH", "invalid-no-leading-slash"),
        ])
        .create()
}

fn create_colliding_paths_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(OpenApiServiceProvider::with_spec(sample_spec()));
        })
        .with_envs([
            ("OPENAPI_ENABLED", "true"),
            ("OPENAPI_DOCS_PATH", "/reference/"),
            ("OPENAPI_SPEC_PATH", "/reference"),
        ])
        .create()
}

#[laravel::test(app = create_invalid_spec_path_app)]
async fn invalid_spec_path_fallback_works_consistently_on_both_endpoints(
    app: Application,
) -> laravel::Result<()> {
    let spec_resp = app.get("/api/openapi.json").await;
    spec_resp.assert_ok();
    let docs_resp = app.get("/api/docs").await;
    docs_resp.assert_ok();
    assert!(docs_resp.text().contains("/api/openapi.json"));
    Ok(())
}

#[laravel::test(app = create_colliding_paths_app)]
async fn colliding_docs_and_spec_paths_fall_back_to_distinct_defaults(
    app: Application,
) -> laravel::Result<()> {
    app.get("/api/openapi.json").await.assert_ok();
    let docs = app.get("/api/docs").await;
    docs.assert_ok();
    assert!(docs.text().contains("/api/openapi.json"));
    Ok(())
}

#[test]
fn registry_panic_safety_reentrant_reads_and_snapshot_isolation() {
    let reg = OpenApiRegistry::new(OpenApiSpec::new("Original", "1.0.0"));

    // Panicking mutation must leave the live spec completely untouched.
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        reg.mutate(|spec| {
            spec.info.title = "Corrupted Partial".to_owned();
            panic!("boom during mutation");
        });
    }));
    assert!(panicked.is_err());
    assert_eq!(reg.spec().info.title, "Original");

    // Reentrant read, Debug, and nested reads inside mutate/read must never deadlock.
    reg.mutate(|spec| {
        let dbg = format!("{reg:?}");
        assert!(dbg.contains("Original"));
        let title_from_read = reg.read(|s| s.info.title.clone());
        assert_eq!(title_from_read, "Original");
        spec.info.title = "Updated".to_owned();
    });
    assert_eq!(reg.spec().info.title, "Updated");

    // Calling set_spec inside read does not deadlock and keeps the earlier snapshot immutable.
    reg.read(|snap| {
        assert_eq!(snap.info.title, "Updated");
        reg.set_spec(OpenApiSpec::new("Replaced", "2.0.0"));
        assert_eq!(snap.info.title, "Updated");
    });
    assert_eq!(reg.spec().info.title, "Replaced");
}

#[test]
fn config_rejects_identical_normalized_paths_and_subtitle_resolution_matches() {
    let mut cfg = OpenApiConfig::new();
    cfg.docs_path = "/reference/".to_owned();
    cfg.spec_path = "/reference".to_owned();
    assert!(cfg.validate().is_err());

    let mut sub_cfg = OpenApiConfig::new();
    for subtitle in ["", "   ", "Custom Sub"] {
        sub_cfg.subtitle = subtitle.to_owned();
        let permissive = DocsRenderOptions::from_config("API", &sub_cfg);
        let strict = DocsRenderOptions::try_from_config("API", &sub_cfg, None, None).unwrap();
        assert_eq!(permissive.subtitle, strict.subtitle);
    }

    // Storage fallback and try/catch fallback rendering exist in generated HTML.
    let html = render_docs_html("Fallback Check", &OpenApiConfig::new(), None);
    assert!(html.contains("setThemePreference"));
    assert!(html.contains("memoryStore"));
    assert!(html.contains("renderFallback"));
    assert!(html.contains("container.replaceChildren()"));
}

#[test]
fn schema_nullable_and_object_required_dedup_conform_to_json_schema_2020_12() {
    // Sibling keyword with anyOf containing null must NOT be returned unchanged.
    let sibling = json!({
        "type": "string",
        "anyOf": [{ "type": "string" }, { "type": "null" }]
    });
    assert_eq!(
        schema::nullable(sibling.clone()),
        json!({ "anyOf": [sibling, { "type": "null" }] })
    );

    // Conditional if/then/else schemas must be wrapped in anyOf instead of type widening.
    let conditional = json!({
        "type": "string",
        "if": { "type": "null" },
        "then": false
    });
    assert_eq!(
        schema::nullable(conditional.clone()),
        json!({ "anyOf": [conditional, { "type": "null" }] })
    );

    // Repeated required names are deduplicated preserving order.
    let obj = schema::object(
        [("id", schema::string()), ("name", schema::string())],
        ["id", "name", "id"],
    );
    assert_eq!(obj["required"], json!(["id", "name"]));
}

#[test]
fn spec_validation_enforces_openapi_3_1_rules_and_null_examples_roundtrip() {
    use laravel_rust_openapi::MediaType;

    // OpenAPI version grammar checks.
    for valid_ver in ["3.1.0", "3.1.1", "3.1.12"] {
        let mut s = OpenApiSpec::new("API", "1.0.0");
        s.openapi = valid_ver.to_owned();
        assert!(s.validate().is_ok(), "expected {valid_ver} to be valid");
    }
    for bad_ver in ["3.1.", "3.1.invalid", "3.1.0.1", " 3.1.0 ", "3.1.01", "3.0.3"] {
        let mut s = OpenApiSpec::new("API", "1.0.0");
        s.openapi = bad_ver.to_owned();
        assert!(
            matches!(s.validate(), Err(OpenApiError::InvalidVersion { .. })),
            "expected {bad_ver} to fail"
        );
    }

    // License mutually exclusive identifier vs url.
    let lic_url = License::mit().url("https://opensource.org/licenses/MIT");
    assert_eq!(lic_url.identifier, None);
    assert_eq!(lic_url.url.as_deref(), Some("https://opensource.org/licenses/MIT"));
    let lic_id = lic_url.identifier("MIT");
    assert_eq!(lic_id.url, None);
    assert_eq!(lic_id.identifier.as_deref(), Some("MIT"));

    let manual_conflict = OpenApiSpec::new("API", "1.0.0").license(License {
        name: "MIT".into(),
        identifier: Some("MIT".into()),
        url: Some("https://example.com/mit".into()),
    });
    assert!(matches!(
        manual_conflict.validate(),
        Err(OpenApiError::InvalidLicense { .. })
    ));

    // Empty responses rejected.
    let no_resp = OpenApiSpec::builder("API", "1.0.0")
        .get("/ping", Operation::new())
        .build_validated();
    assert!(matches!(no_resp, Err(OpenApiError::InvalidOperation { .. })));

    // Response status keys validated.
    for valid_status in ["200", "204", "404", "599", "100", "default", "2XX", "4XX", "5XX"] {
        let ok = OpenApiSpec::builder("API", "1.0.0")
            .get("/ping", Operation::new().response(valid_status, ResponseSpec::new("ok")))
            .build_validated();
        assert!(ok.is_ok(), "status {valid_status} should be valid");
    }
    for bad_status in ["0", "99", "600", "999", "success", "20X", "2xx", "6XX"] {
        let err = OpenApiSpec::builder("API", "1.0.0")
            .get("/ping", Operation::new().response(bad_status, ResponseSpec::new("bad")))
            .build_validated();
        assert!(
            matches!(err, Err(OpenApiError::InvalidOperation { .. })),
            "status {bad_status} should fail"
        );
    }

    // Path template parameter checks (missing, extra, optional, inherited, empty path item).
    let missing_param = OpenApiSpec::builder("API", "1.0.0")
        .get("/users/{id}", Operation::new().response(200, ResponseSpec::new("ok")))
        .build_validated();
    assert!(matches!(missing_param, Err(OpenApiError::InvalidOperation { .. })));

    let optional_path_param = OpenApiSpec::builder("API", "1.0.0")
        .get(
            "/users/{id}",
            Operation::new()
                .parameter(Parameter::path("id", schema::string()).required(false))
                .response(200, ResponseSpec::new("ok")),
        )
        .build_validated();
    assert!(matches!(optional_path_param, Err(OpenApiError::InvalidOperation { .. })));

    let extra_path_param = OpenApiSpec::builder("API", "1.0.0")
        .get(
            "/users",
            Operation::new()
                .parameter(Parameter::path("id", schema::string()))
                .response(200, ResponseSpec::new("ok")),
        )
        .build_validated();
    assert!(matches!(extra_path_param, Err(OpenApiError::InvalidOperation { .. })));

    // Empty PathItem on templated path is permitted by OpenAPI.
    let empty_path_item = OpenApiSpec::builder("API", "1.0.0")
        .path("/users/{id}", PathItem::new())
        .build_validated();
    assert!(empty_path_item.is_ok());

    // Merging two PathItems with the same shared parameter deduplicates by (name, location).
    let merged = OpenApiSpec::builder("API", "1.0.0")
        .path(
            "/users/{id}",
            PathItem::new()
                .parameter(Parameter::path("id", schema::string()).description("first"))
                .get(Operation::new().response(200, ResponseSpec::new("ok"))),
        )
        .path(
            "/users/{id}",
            PathItem::new()
                .parameter(Parameter::path("id", schema::string()).description("second"))
                .delete(Operation::new().response(204, ResponseSpec::new("deleted"))),
        )
        .build_validated()
        .expect("merged path item should validate");
    let params = &merged.paths["/users/{id}"].parameters;
    assert_eq!(params.len(), 1);
    assert_eq!(params[0].description.as_deref(), Some("second"));

    // Duplicate operation parameters caught by validate().
    let dup_op_params = OpenApiSpec::builder("API", "1.0.0")
        .get(
            "/search",
            Operation::new()
                .parameter(Parameter::query("q", schema::string(), false))
                .parameter(Parameter::query("q", schema::string(), true))
                .response(200, ResponseSpec::new("ok")),
        )
        .build_validated();
    assert!(matches!(dup_op_params, Err(OpenApiError::InvalidOperation { .. })));

    // Duplicate operationId caught across distinct paths.
    let dup_op_id = OpenApiSpec::builder("API", "1.0.0")
        .get(
            "/a",
            Operation::new()
                .operation_id("sameId")
                .response(200, ResponseSpec::new("ok")),
        )
        .get(
            "/b",
            Operation::new()
                .operation_id("sameId")
                .response(200, ResponseSpec::new("ok")),
        )
        .build_validated();
    assert!(matches!(
        dup_op_id,
        Err(OpenApiError::DuplicateOperationId { ref operation_id, .. }) if operation_id == "sameId"
    ));

    // Component name validation.
    assert!(
        OpenApiSpec::builder("API", "1.0.0")
            .schema("User.v1_DTO-2", schema::string())
            .build_validated()
            .is_ok()
    );
    for bad_name in ["User Name", "a/b", "User$1"] {
        assert!(matches!(
            OpenApiSpec::builder("API", "1.0.0")
                .schema(bad_name, schema::string())
                .build_validated(),
            Err(OpenApiError::InvalidComponentName { kind: "schema", .. })
        ));
        assert!(matches!(
            OpenApiSpec::builder("API", "1.0.0")
                .security_scheme(bad_name, SecurityScheme::bearer(None))
                .build_validated(),
            Err(OpenApiError::InvalidComponentName {
                kind: "security scheme",
                ..
            })
        ));
    }

    // Explicit JSON null examples survive serialize-deserialize round-trip.
    let p_null = Parameter::query("cursor", schema::nullable(schema::string()), false)
        .example(Value::Null);
    let p_json = serde_json::to_string(&p_null).unwrap();
    assert!(p_json.contains(r#""example":null"#));
    let p_back: Parameter = serde_json::from_str(&p_json).unwrap();
    assert_eq!(p_back.example, Some(Value::Null));

    let p_absent: Parameter =
        serde_json::from_str(r#"{"name":"cursor","in":"query"}"#).unwrap();
    assert_eq!(p_absent.example, None);

    let m_null = MediaType::new(schema::nullable(schema::string())).example(Value::Null);
    let m_json = serde_json::to_string(&m_null).unwrap();
    assert!(m_json.contains(r#""example":null"#));
    let m_back: MediaType = serde_json::from_str(&m_json).unwrap();
    assert_eq!(m_back.example, Some(Value::Null));

    let m_absent: MediaType = serde_json::from_str(r#"{}"#).unwrap();
    assert_eq!(m_absent.example, None);
}
