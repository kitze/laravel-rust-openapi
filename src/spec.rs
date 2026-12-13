//! Ergonomic OpenAPI 3.1.0 document model, fluent builder, and validation helpers.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::OpenApiError;

fn deserialize_present_value<'de, D>(deserializer: D) -> Result<Option<Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Value::deserialize(deserializer).map(Some)
}

/// The OpenAPI specification version emitted by [`OpenApiSpec`].
pub const OPENAPI_VERSION: &str = "3.1.0";

/// JSON media type used by `.json_request_body(...)` and `.json_response(...)`.
pub const APPLICATION_JSON: &str = "application/json";

/// A single OpenAPI security requirement entry mapping security scheme names to required scopes.
pub type SecurityRequirement = BTreeMap<String, Vec<String>>;

fn is_false(value: &bool) -> bool {
    !*value
}

/// Helper trait allowing response status codes to be passed as either `u16` (e.g. `200`) or
/// strings (e.g. `"200"`, `"default"`, `"4XX"`).
pub trait IntoStatusKey {
    /// Converts the value into an OpenAPI response status key.
    fn into_status_key(self) -> String;
}

impl IntoStatusKey for u16 {
    fn into_status_key(self) -> String {
        self.to_string()
    }
}

impl IntoStatusKey for &str {
    fn into_status_key(self) -> String {
        self.to_owned()
    }
}

impl IntoStatusKey for String {
    fn into_status_key(self) -> String {
        self
    }
}

/// Root OpenAPI 3.1.0 specification document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenApiSpec {
    /// Semantic version of the OpenAPI Specification (`"3.1.0"`).
    pub openapi: String,

    /// Metadata about the API.
    pub info: Info,

    /// Target server base URLs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<Server>,

    /// Top-level tags for organizing operations in documentation UIs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<Tag>,

    /// Available API paths and operations.
    #[serde(default)]
    pub paths: BTreeMap<String, PathItem>,

    /// Reusable schemas and security schemes.
    #[serde(default, skip_serializing_if = "Components::is_empty")]
    pub components: Components,

    /// Global security requirements applied to operations unless overridden.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub security: Vec<SecurityRequirement>,
}

impl Default for OpenApiSpec {
    fn default() -> Self {
        Self::new("API", "1.0.0")
    }
}

impl OpenApiSpec {
    /// Creates a new OpenAPI 3.1.0 specification with the given title and version.
    #[must_use]
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            openapi: OPENAPI_VERSION.to_owned(),
            info: Info::new(title, version),
            servers: Vec::new(),
            tags: Vec::new(),
            paths: BTreeMap::new(),
            components: Components::default(),
            security: Vec::new(),
        }
    }

    /// Starts a fluent [`OpenApiSpecBuilder`] targeting OpenAPI 3.1.0.
    #[must_use]
    pub fn builder(title: impl Into<String>, version: impl Into<String>) -> OpenApiSpecBuilder {
        OpenApiSpecBuilder {
            spec: Self::new(title, version),
        }
    }

    /// Sets `info.summary`.
    #[must_use]
    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.info.summary = Some(summary.into());
        self
    }

    /// Sets `info.description`.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.info.description = Some(description.into());
        self
    }

    /// Sets `info.termsOfService`.
    #[must_use]
    pub fn terms_of_service(mut self, url: impl Into<String>) -> Self {
        self.info.terms_of_service = Some(url.into());
        self
    }

    /// Sets `info.contact`.
    #[must_use]
    pub fn contact(mut self, contact: Contact) -> Self {
        self.info.contact = Some(contact);
        self
    }

    /// Sets `info.license`.
    #[must_use]
    pub fn license(mut self, license: License) -> Self {
        self.info.license = Some(license);
        self
    }

    /// Appends a [`Server`] entry.
    #[must_use]
    pub fn server(mut self, server: Server) -> Self {
        self.servers.push(server);
        self
    }

    /// Appends a [`Tag`] entry.
    #[must_use]
    pub fn tag(mut self, tag: Tag) -> Self {
        self.tags.push(tag);
        self
    }

    /// Inserts or merges a [`PathItem`] at `path`.
    #[must_use]
    pub fn path(mut self, path: impl Into<String>, item: PathItem) -> Self {
        self.add_path(path, item);
        self
    }

    /// Inserts or merges a [`PathItem`] in place.
    pub fn add_path(&mut self, path: impl Into<String>, item: PathItem) -> &mut Self {
        let entry = self.paths.entry(path.into()).or_default();
        entry.merge(item);
        self
    }

    /// Attaches an [`Operation`] for `method` and `path`, preserving existing operations on the
    /// same path.
    #[must_use]
    pub fn operation(
        mut self,
        method: HttpMethod,
        path: impl Into<String>,
        operation: Operation,
    ) -> Self {
        self.add_operation(method, path, operation);
        self
    }

    /// Attaches an [`Operation`] in place for `method` and `path`.
    pub fn add_operation(
        &mut self,
        method: HttpMethod,
        path: impl Into<String>,
        operation: Operation,
    ) -> &mut Self {
        self.paths
            .entry(path.into())
            .or_default()
            .set_operation(method, operation);
        self
    }

    /// Registers a `GET` operation at `path`.
    #[must_use]
    pub fn get(self, path: impl Into<String>, operation: Operation) -> Self {
        self.operation(HttpMethod::Get, path, operation)
    }

    /// Registers a `POST` operation at `path`.
    #[must_use]
    pub fn post(self, path: impl Into<String>, operation: Operation) -> Self {
        self.operation(HttpMethod::Post, path, operation)
    }

    /// Registers a `PUT` operation at `path`.
    #[must_use]
    pub fn put(self, path: impl Into<String>, operation: Operation) -> Self {
        self.operation(HttpMethod::Put, path, operation)
    }

    /// Registers a `PATCH` operation at `path`.
    #[must_use]
    pub fn patch(self, path: impl Into<String>, operation: Operation) -> Self {
        self.operation(HttpMethod::Patch, path, operation)
    }

    /// Registers a `DELETE` operation at `path`.
    #[must_use]
    pub fn delete(self, path: impl Into<String>, operation: Operation) -> Self {
        self.operation(HttpMethod::Delete, path, operation)
    }

    /// Registers a `HEAD` operation at `path`.
    #[must_use]
    pub fn head(self, path: impl Into<String>, operation: Operation) -> Self {
        self.operation(HttpMethod::Head, path, operation)
    }

    /// Registers an `OPTIONS` operation at `path`.
    #[must_use]
    pub fn options(self, path: impl Into<String>, operation: Operation) -> Self {
        self.operation(HttpMethod::Options, path, operation)
    }

    /// Registers a reusable schema under `components.schemas`.
    #[must_use]
    pub fn schema(mut self, name: impl Into<String>, schema: Value) -> Self {
        self.components.schemas.insert(name.into(), schema);
        self
    }

    /// Registers a reusable security scheme under `components.securitySchemes`.
    #[must_use]
    pub fn security_scheme(mut self, name: impl Into<String>, scheme: SecurityScheme) -> Self {
        self.components.security_schemes.insert(name.into(), scheme);
        self
    }

    /// Appends a global security requirement to `security`.
    #[must_use]
    pub fn security<I, S>(mut self, name: impl Into<String>, scopes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut req = SecurityRequirement::new();
        req.insert(
            name.into(),
            scopes.into_iter().map(|s| s.as_ref().to_owned()).collect(),
        );
        self.security.push(req);
        self
    }

    /// Validates structural invariants of this OpenAPI 3.1 specification.
    ///
    /// Checks:
    /// - `openapi` starts with `"3.1."`
    /// - `info.title` and `info.version` are non-empty
    /// - every server URL is non-empty
    /// - every path starts with `/` and contains no control characters or whitespace
    /// - every component schema name and security scheme name is non-empty
    /// - every `apiKey` / `http` / `openIdConnect` security scheme has valid required fields
    pub fn validate(&self) -> Result<(), OpenApiError> {
        if !is_valid_openapi_3_1_version(&self.openapi) {
            return Err(OpenApiError::InvalidVersion {
                version: self.openapi.clone(),
            });
        }

        if self.info.title.trim().is_empty() {
            return Err(OpenApiError::EmptyTitle);
        }

        if self.info.version.trim().is_empty() {
            return Err(OpenApiError::EmptyVersion);
        }

        if let Some(license) = &self.info.license {
            if license.name.trim().is_empty() {
                return Err(OpenApiError::InvalidLicense {
                    reason: "license.name must not be empty.".to_owned(),
                });
            }
            if license.identifier.is_some() && license.url.is_some() {
                return Err(OpenApiError::InvalidLicense {
                    reason: "license.identifier and license.url are mutually exclusive in OpenAPI 3.1."
                        .to_owned(),
                });
            }
        }

        for server in &self.servers {
            if server.url.trim().is_empty() {
                return Err(OpenApiError::EmptyServerUrl);
            }
        }

        let mut seen_operation_ids: BTreeSet<&str> = BTreeSet::new();

        for (path, path_item) in &self.paths {
            if !path.starts_with('/')
                || path
                    .bytes()
                    .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
            {
                return Err(OpenApiError::InvalidPath { path: path.clone() });
            }

            let template_params = extract_path_template_params(path)?;
            validate_parameter_list(path, "path", &path_item.parameters, &template_params)?;

            let path_level_path_params: BTreeSet<&str> = path_item
                .parameters
                .iter()
                .filter(|p| p.location == ParameterLocation::Path)
                .map(|p| p.name.as_str())
                .collect();

            for (method, op) in path_item.populated_operations() {
                let method_name = method.as_str();

                if op.responses.is_empty() {
                    return Err(OpenApiError::InvalidOperation {
                        path: path.clone(),
                        method: method_name.to_owned(),
                        reason: "responses must contain at least one response entry.".to_owned(),
                    });
                }

                for status_key in op.responses.keys() {
                    if !is_valid_response_status_key(status_key) {
                        return Err(OpenApiError::InvalidOperation {
                            path: path.clone(),
                            method: method_name.to_owned(),
                            reason: format!(
                                "invalid response status key '{status_key}'; expected 'default', 100-599, or 1XX-5XX."
                            ),
                        });
                    }
                }

                if let Some(op_id) = op.operation_id.as_deref() {
                    if op_id.trim().is_empty() {
                        return Err(OpenApiError::InvalidOperation {
                            path: path.clone(),
                            method: method_name.to_owned(),
                            reason: "operationId must not be empty.".to_owned(),
                        });
                    }
                    if !seen_operation_ids.insert(op_id) {
                        return Err(OpenApiError::DuplicateOperationId {
                            operation_id: op_id.to_owned(),
                            path: path.clone(),
                            method: method_name.to_owned(),
                        });
                    }
                }

                validate_parameter_list(path, method_name, &op.parameters, &template_params)?;

                let mut effective_path_params = path_level_path_params.clone();
                for param in &op.parameters {
                    if param.location == ParameterLocation::Path {
                        effective_path_params.insert(param.name.as_str());
                    }
                }

                for tmpl_name in &template_params {
                    if !effective_path_params.contains(tmpl_name.as_str()) {
                        return Err(OpenApiError::InvalidOperation {
                            path: path.clone(),
                            method: method_name.to_owned(),
                            reason: format!(
                                "missing required path parameter '{tmpl_name}' declared in path template."
                            ),
                        });
                    }
                }
            }
        }

        for name in self.components.schemas.keys() {
            if name.trim().is_empty() {
                return Err(OpenApiError::EmptySchemaName);
            }
            if !valid_component_name(name) {
                return Err(OpenApiError::InvalidComponentName {
                    kind: "schema",
                    name: name.clone(),
                });
            }
        }

        for (name, scheme) in &self.components.security_schemes {
            if name.trim().is_empty() {
                return Err(OpenApiError::EmptySecuritySchemeName);
            }
            if !valid_component_name(name) {
                return Err(OpenApiError::InvalidComponentName {
                    kind: "security scheme",
                    name: name.clone(),
                });
            }
            match scheme {
                SecurityScheme::Http { scheme, .. } if scheme.trim().is_empty() => {
                    return Err(OpenApiError::InvalidSecurityScheme {
                        name: name.clone(),
                        reason: "HTTP auth scheme must not be empty.".to_owned(),
                    });
                }
                SecurityScheme::ApiKey { name: key_name, .. } if key_name.trim().is_empty() => {
                    return Err(OpenApiError::InvalidSecurityScheme {
                        name: name.clone(),
                        reason: "apiKey parameter/header name must not be empty.".to_owned(),
                    });
                }
                SecurityScheme::OpenIdConnect {
                    open_id_connect_url,
                    ..
                } if open_id_connect_url.trim().is_empty() => {
                    return Err(OpenApiError::InvalidSecurityScheme {
                        name: name.clone(),
                        reason: "openIdConnectUrl must not be empty.".to_owned(),
                    });
                }
                _ => {}
            }
        }

        Ok(())
    }

    /// Serializes the specification to compact JSON.
    pub fn to_json(&self) -> Result<String, OpenApiError> {
        Ok(serde_json::to_string(self)?)
    }

    /// Serializes the specification to pretty-printed JSON.
    pub fn to_pretty_json(&self) -> Result<String, OpenApiError> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

/// Fluent builder for constructing an [`OpenApiSpec`].
#[derive(Debug, Clone, PartialEq)]
pub struct OpenApiSpecBuilder {
    spec: OpenApiSpec,
}

impl OpenApiSpecBuilder {
    /// Sets `info.summary`.
    #[must_use]
    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.spec = self.spec.summary(summary);
        self
    }

    /// Sets `info.description`.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.spec = self.spec.description(description);
        self
    }

    /// Sets `info.termsOfService`.
    #[must_use]
    pub fn terms_of_service(mut self, url: impl Into<String>) -> Self {
        self.spec = self.spec.terms_of_service(url);
        self
    }

    /// Sets `info.contact`.
    #[must_use]
    pub fn contact(mut self, contact: Contact) -> Self {
        self.spec = self.spec.contact(contact);
        self
    }

    /// Sets `info.license`.
    #[must_use]
    pub fn license(mut self, license: License) -> Self {
        self.spec = self.spec.license(license);
        self
    }

    /// Appends a [`Server`].
    #[must_use]
    pub fn server(mut self, server: Server) -> Self {
        self.spec = self.spec.server(server);
        self
    }

    /// Appends a [`Tag`].
    #[must_use]
    pub fn tag(mut self, tag: Tag) -> Self {
        self.spec = self.spec.tag(tag);
        self
    }

    /// Inserts or merges a [`PathItem`] at `path`.
    #[must_use]
    pub fn path(mut self, path: impl Into<String>, item: PathItem) -> Self {
        self.spec = self.spec.path(path, item);
        self
    }

    /// Registers an [`Operation`] for `method` and `path`.
    #[must_use]
    pub fn operation(
        mut self,
        method: HttpMethod,
        path: impl Into<String>,
        operation: Operation,
    ) -> Self {
        self.spec = self.spec.operation(method, path, operation);
        self
    }

    /// Registers a `GET` operation at `path`.
    #[must_use]
    pub fn get(mut self, path: impl Into<String>, operation: Operation) -> Self {
        self.spec = self.spec.get(path, operation);
        self
    }

    /// Registers a `POST` operation at `path`.
    #[must_use]
    pub fn post(mut self, path: impl Into<String>, operation: Operation) -> Self {
        self.spec = self.spec.post(path, operation);
        self
    }

    /// Registers a `PUT` operation at `path`.
    #[must_use]
    pub fn put(mut self, path: impl Into<String>, operation: Operation) -> Self {
        self.spec = self.spec.put(path, operation);
        self
    }

    /// Registers a `PATCH` operation at `path`.
    #[must_use]
    pub fn patch(mut self, path: impl Into<String>, operation: Operation) -> Self {
        self.spec = self.spec.patch(path, operation);
        self
    }

    /// Registers a `DELETE` operation at `path`.
    #[must_use]
    pub fn delete(mut self, path: impl Into<String>, operation: Operation) -> Self {
        self.spec = self.spec.delete(path, operation);
        self
    }

    /// Registers a `HEAD` operation at `path`.
    #[must_use]
    pub fn head(mut self, path: impl Into<String>, operation: Operation) -> Self {
        self.spec = self.spec.head(path, operation);
        self
    }

    /// Registers an `OPTIONS` operation at `path`.
    #[must_use]
    pub fn options(mut self, path: impl Into<String>, operation: Operation) -> Self {
        self.spec = self.spec.options(path, operation);
        self
    }

    /// Registers a reusable schema under `components.schemas`.
    #[must_use]
    pub fn schema(mut self, name: impl Into<String>, schema: Value) -> Self {
        self.spec = self.spec.schema(name, schema);
        self
    }

    /// Registers a reusable security scheme under `components.securitySchemes`.
    #[must_use]
    pub fn security_scheme(mut self, name: impl Into<String>, scheme: SecurityScheme) -> Self {
        self.spec = self.spec.security_scheme(name, scheme);
        self
    }

    /// Appends a global security requirement.
    #[must_use]
    pub fn security<I, S>(mut self, name: impl Into<String>, scopes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.spec = self.spec.security(name, scopes);
        self
    }

    /// Finalizes and returns the [`OpenApiSpec`].
    #[must_use]
    pub fn build(self) -> OpenApiSpec {
        self.spec
    }

    /// Validates and returns the [`OpenApiSpec`].
    pub fn build_validated(self) -> Result<OpenApiSpec, OpenApiError> {
        self.spec.validate()?;
        Ok(self.spec)
    }
}

/// OpenAPI `info` object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Info {
    /// Title of the API.
    pub title: String,

    /// Version of the OpenAPI document (distinct from the OpenAPI Specification version).
    pub version: String,

    /// Short summary of the API (OpenAPI 3.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,

    /// Longer description of the API (CommonMark supported).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    /// URL to the Terms of Service for the API.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "termsOfService"
    )]
    pub terms_of_service: Option<String>,

    /// Contact information for the exposed API.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<Contact>,

    /// License information for the exposed API.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<License>,
}

impl Info {
    /// Creates a new [`Info`] object with required `title` and `version`.
    #[must_use]
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            version: version.into(),
            summary: None,
            description: None,
            terms_of_service: None,
            contact: None,
            license: None,
        }
    }
}

/// OpenAPI `contact` object.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    /// Identifying name of the contact person or organization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,

    /// URL pointing to the contact information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,

    /// Email address of the contact person or organization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

impl Contact {
    /// Creates an empty [`Contact`] builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the contact name.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Sets the contact URL.
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// Sets the contact email address.
    #[must_use]
    pub fn email(mut self, email: impl Into<String>) -> Self {
        self.email = Some(email.into());
        self
    }
}

/// OpenAPI `license` object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct License {
    /// License name used for the API.
    pub name: String,

    /// SPDX license identifier (OpenAPI 3.1; mutually exclusive with `url`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identifier: Option<String>,

    /// URL to the license used for the API.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl License {
    /// Creates a new [`License`] with the given name.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            identifier: None,
            url: None,
        }
    }

    /// Convenience constructor for the MIT license with SPDX identifier `"MIT"`.
    #[must_use]
    pub fn mit() -> Self {
        Self::new("MIT").identifier("MIT")
    }

    /// Sets the SPDX license identifier (clears any mutually exclusive `url`).
    #[must_use]
    pub fn identifier(mut self, identifier: impl Into<String>) -> Self {
        self.identifier = Some(identifier.into());
        self.url = None;
        self
    }

    /// Sets the license URL (clears any mutually exclusive `identifier`).
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self.identifier = None;
        self
    }
}

/// OpenAPI `server` object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Server {
    /// URL to the target host.
    pub url: String,

    /// Optional description of the server environment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl Server {
    /// Creates a new [`Server`] pointing to `url`.
    #[must_use]
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            description: None,
        }
    }

    /// Sets the server description.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// OpenAPI `tag` object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tag {
    /// Name of the tag.
    pub name: String,

    /// Optional description for the tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl Tag {
    /// Creates a new [`Tag`] with the given name.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: None,
        }
    }

    /// Sets the tag description.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// Supported HTTP methods for OpenAPI path operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
}

impl HttpMethod {
    /// Lowercase OpenAPI path item field name for this method.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "get",
            Self::Post => "post",
            Self::Put => "put",
            Self::Patch => "patch",
            Self::Delete => "delete",
            Self::Head => "head",
            Self::Options => "options",
        }
    }
}

/// OpenAPI `pathItem` object grouping operations available on a single path.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PathItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub get: Option<Operation>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post: Option<Operation>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub put: Option<Operation>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<Operation>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete: Option<Operation>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<Operation>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Operation>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<Parameter>,
}

impl PathItem {
    /// Creates an empty [`PathItem`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the path-level summary.
    #[must_use]
    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    /// Sets the path-level description.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Adds a parameter shared by all operations on this path.
    #[must_use]
    pub fn parameter(mut self, parameter: Parameter) -> Self {
        self.parameters.push(parameter);
        self
    }

    /// Sets an operation for `method` in place.
    pub fn set_operation(&mut self, method: HttpMethod, operation: Operation) -> &mut Self {
        match method {
            HttpMethod::Get => self.get = Some(operation),
            HttpMethod::Post => self.post = Some(operation),
            HttpMethod::Put => self.put = Some(operation),
            HttpMethod::Patch => self.patch = Some(operation),
            HttpMethod::Delete => self.delete = Some(operation),
            HttpMethod::Head => self.head = Some(operation),
            HttpMethod::Options => self.options = Some(operation),
        }
        self
    }

    /// Fluent helper setting an operation for `method`.
    #[must_use]
    pub fn operation(mut self, method: HttpMethod, operation: Operation) -> Self {
        self.set_operation(method, operation);
        self
    }

    /// Sets the `GET` operation.
    #[must_use]
    pub fn get(self, operation: Operation) -> Self {
        self.operation(HttpMethod::Get, operation)
    }

    /// Sets the `POST` operation.
    #[must_use]
    pub fn post(self, operation: Operation) -> Self {
        self.operation(HttpMethod::Post, operation)
    }

    /// Sets the `PUT` operation.
    #[must_use]
    pub fn put(self, operation: Operation) -> Self {
        self.operation(HttpMethod::Put, operation)
    }

    /// Sets the `PATCH` operation.
    #[must_use]
    pub fn patch(self, operation: Operation) -> Self {
        self.operation(HttpMethod::Patch, operation)
    }

    /// Sets the `DELETE` operation.
    #[must_use]
    pub fn delete(self, operation: Operation) -> Self {
        self.operation(HttpMethod::Delete, operation)
    }

    /// Sets the `HEAD` operation.
    #[must_use]
    pub fn head(self, operation: Operation) -> Self {
        self.operation(HttpMethod::Head, operation)
    }

    /// Sets the `OPTIONS` operation.
    #[must_use]
    pub fn options(self, operation: Operation) -> Self {
        self.operation(HttpMethod::Options, operation)
    }

    /// Merges fields from `other` into `self` (present operations overwrite, absent ones remain).
    pub fn merge(&mut self, other: Self) {
        if other.summary.is_some() {
            self.summary = other.summary;
        }
        if other.description.is_some() {
            self.description = other.description;
        }
        if other.get.is_some() {
            self.get = other.get;
        }
        if other.post.is_some() {
            self.post = other.post;
        }
        if other.put.is_some() {
            self.put = other.put;
        }
        if other.patch.is_some() {
            self.patch = other.patch;
        }
        if other.delete.is_some() {
            self.delete = other.delete;
        }
        if other.head.is_some() {
            self.head = other.head;
        }
        if other.options.is_some() {
            self.options = other.options;
        }
        for param in other.parameters {
            if let Some(existing) = self
                .parameters
                .iter_mut()
                .find(|p| p.name == param.name && p.location == param.location)
            {
                *existing = param;
            } else {
                self.parameters.push(param);
            }
        }
    }

    fn populated_operations(&self) -> Vec<(HttpMethod, &Operation)> {
        let mut ops = Vec::new();
        if let Some(op) = &self.get {
            ops.push((HttpMethod::Get, op));
        }
        if let Some(op) = &self.post {
            ops.push((HttpMethod::Post, op));
        }
        if let Some(op) = &self.put {
            ops.push((HttpMethod::Put, op));
        }
        if let Some(op) = &self.patch {
            ops.push((HttpMethod::Patch, op));
        }
        if let Some(op) = &self.delete {
            ops.push((HttpMethod::Delete, op));
        }
        if let Some(op) = &self.head {
            ops.push((HttpMethod::Head, op));
        }
        if let Some(op) = &self.options {
            ops.push((HttpMethod::Options, op));
        }
        ops
    }
}

/// OpenAPI `operation` object describing a single HTTP endpoint.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Operation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "operationId"
    )]
    pub operation_id: Option<String>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<Parameter>,

    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "requestBody"
    )]
    pub request_body: Option<RequestBody>,

    #[serde(default)]
    pub responses: BTreeMap<String, ResponseSpec>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub security: Option<Vec<SecurityRequirement>>,

    #[serde(default, skip_serializing_if = "is_false")]
    pub deprecated: bool,
}

impl Operation {
    /// Creates an empty [`Operation`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the short summary of the operation.
    #[must_use]
    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    /// Sets the detailed description of the operation.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Sets the unique `operationId`.
    #[must_use]
    pub fn operation_id(mut self, operation_id: impl Into<String>) -> Self {
        self.operation_id = Some(operation_id.into());
        self
    }

    /// Appends a single tag to the operation.
    #[must_use]
    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    /// Appends multiple tags to the operation.
    #[must_use]
    pub fn tags<I, S>(mut self, tags: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.tags.extend(tags.into_iter().map(Into::into));
        self
    }

    /// Appends a [`Parameter`] (path, query, header, or cookie).
    #[must_use]
    pub fn parameter(mut self, parameter: Parameter) -> Self {
        self.parameters.push(parameter);
        self
    }

    /// Sets a custom [`RequestBody`].
    #[must_use]
    pub fn request_body(mut self, request_body: RequestBody) -> Self {
        self.request_body = Some(request_body);
        self
    }

    /// Sets an `application/json` request body with the given JSON Schema.
    #[must_use]
    pub fn json_request_body(mut self, schema: Value, required: bool) -> Self {
        self.request_body = Some(RequestBody::json(schema, required));
        self
    }

    /// Adds a response for `status` (e.g. `200`, `"204"`, `"default"`).
    #[must_use]
    pub fn response(mut self, status: impl IntoStatusKey, response: ResponseSpec) -> Self {
        self.responses.insert(status.into_status_key(), response);
        self
    }

    /// Adds an `application/json` response for `status`.
    #[must_use]
    pub fn json_response(
        self,
        status: impl IntoStatusKey,
        description: impl Into<String>,
        schema: Value,
    ) -> Self {
        self.response(status, ResponseSpec::json(description, schema))
    }

    /// Appends a security requirement to this operation (overrides top-level security).
    #[must_use]
    pub fn security<I, S>(mut self, name: impl Into<String>, scopes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut req = SecurityRequirement::new();
        req.insert(
            name.into(),
            scopes.into_iter().map(|s| s.as_ref().to_owned()).collect(),
        );
        self.security.get_or_insert_with(Vec::new).push(req);
        self
    }

    /// Explicitly marks this operation as public (`"security": []`), opting out of top-level
    /// security requirements.
    #[must_use]
    pub fn no_security(mut self) -> Self {
        self.security = Some(Vec::new());
        self
    }

    /// Marks this operation as deprecated.
    #[must_use]
    pub fn deprecated(mut self, deprecated: bool) -> Self {
        self.deprecated = deprecated;
        self
    }
}

/// Location of an OpenAPI [`Parameter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParameterLocation {
    Path,
    Query,
    Header,
    Cookie,
}

/// OpenAPI `parameter` object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parameter {
    pub name: String,

    #[serde(rename = "in")]
    pub location: ParameterLocation,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    #[serde(default)]
    pub required: bool,

    #[serde(default, skip_serializing_if = "is_false")]
    pub deprecated: bool,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<Value>,

    #[serde(
        default,
        deserialize_with = "deserialize_present_value",
        skip_serializing_if = "Option::is_none"
    )]
    pub example: Option<Value>,
}

impl Parameter {
    /// Creates a required path parameter (`in: "path"`, `required: true`).
    #[must_use]
    pub fn path(name: impl Into<String>, schema: Value) -> Self {
        Self {
            name: name.into(),
            location: ParameterLocation::Path,
            description: None,
            required: true,
            deprecated: false,
            schema: Some(schema),
            example: None,
        }
    }

    /// Creates a query string parameter (`in: "query"`).
    #[must_use]
    pub fn query(name: impl Into<String>, schema: Value, required: bool) -> Self {
        Self {
            name: name.into(),
            location: ParameterLocation::Query,
            description: None,
            required,
            deprecated: false,
            schema: Some(schema),
            example: None,
        }
    }

    /// Creates an HTTP header parameter (`in: "header"`).
    #[must_use]
    pub fn header(name: impl Into<String>, schema: Value, required: bool) -> Self {
        Self {
            name: name.into(),
            location: ParameterLocation::Header,
            description: None,
            required,
            deprecated: false,
            schema: Some(schema),
            example: None,
        }
    }

    /// Creates a cookie parameter (`in: "cookie"`).
    #[must_use]
    pub fn cookie(name: impl Into<String>, schema: Value, required: bool) -> Self {
        Self {
            name: name.into(),
            location: ParameterLocation::Cookie,
            description: None,
            required,
            deprecated: false,
            schema: Some(schema),
            example: None,
        }
    }

    /// Sets the parameter description.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Sets whether the parameter is required.
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Marks the parameter as deprecated.
    #[must_use]
    pub fn deprecated(mut self, deprecated: bool) -> Self {
        self.deprecated = deprecated;
        self
    }

    /// Sets an example value for the parameter.
    #[must_use]
    pub fn example(mut self, example: Value) -> Self {
        self.example = Some(example);
        self
    }
}

/// OpenAPI `requestBody` object.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RequestBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    #[serde(default)]
    pub content: BTreeMap<String, MediaType>,

    #[serde(default, skip_serializing_if = "is_false")]
    pub required: bool,
}

impl RequestBody {
    /// Creates an empty [`RequestBody`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an `application/json` [`RequestBody`].
    #[must_use]
    pub fn json(schema: Value, required: bool) -> Self {
        let mut content = BTreeMap::new();
        content.insert(APPLICATION_JSON.to_owned(), MediaType::new(schema));
        Self {
            description: None,
            content,
            required,
        }
    }

    /// Sets the request body description.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Adds a content media type entry.
    #[must_use]
    pub fn content(mut self, media_type: impl Into<String>, media: MediaType) -> Self {
        self.content.insert(media_type.into(), media);
        self
    }

    /// Sets whether the request body is required.
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }
}

/// OpenAPI `mediaType` object.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MediaType {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<Value>,

    #[serde(
        default,
        deserialize_with = "deserialize_present_value",
        skip_serializing_if = "Option::is_none"
    )]
    pub example: Option<Value>,

    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub examples: BTreeMap<String, Value>,
}

impl MediaType {
    /// Creates a [`MediaType`] with the provided JSON Schema.
    #[must_use]
    pub fn new(schema: Value) -> Self {
        Self {
            schema: Some(schema),
            example: None,
            examples: BTreeMap::new(),
        }
    }

    /// Sets a single example payload.
    #[must_use]
    pub fn example(mut self, example: Value) -> Self {
        self.example = Some(example);
        self
    }
}

/// OpenAPI `response` object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResponseSpec {
    pub description: String,

    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub content: BTreeMap<String, MediaType>,

    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, Value>,
}

impl ResponseSpec {
    /// Creates a [`ResponseSpec`] with a description and no response body (e.g. `204 No Content`).
    #[must_use]
    pub fn new(description: impl Into<String>) -> Self {
        Self {
            description: description.into(),
            content: BTreeMap::new(),
            headers: BTreeMap::new(),
        }
    }

    /// Creates an `application/json` [`ResponseSpec`].
    #[must_use]
    pub fn json(description: impl Into<String>, schema: Value) -> Self {
        Self::new(description).content(APPLICATION_JSON, MediaType::new(schema))
    }

    /// Adds a content media type entry to this response.
    #[must_use]
    pub fn content(mut self, media_type: impl Into<String>, media: MediaType) -> Self {
        self.content.insert(media_type.into(), media);
        self
    }

    /// Adds a response header definition.
    #[must_use]
    pub fn header(mut self, name: impl Into<String>, header: Value) -> Self {
        self.headers.insert(name.into(), header);
        self
    }
}

/// OpenAPI `components` object holding reusable schemas and security schemes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Components {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub schemas: BTreeMap<String, Value>,

    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        rename = "securitySchemes"
    )]
    pub security_schemes: BTreeMap<String, SecurityScheme>,
}

impl Components {
    /// Returns `true` when no schemas or security schemes are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.schemas.is_empty() && self.security_schemes.is_empty()
    }
}

/// Location for an `apiKey` [`SecurityScheme`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApiKeyLocation {
    Header,
    Query,
    Cookie,
}

/// OAuth2 flow metadata for [`OAuthFlows`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OAuthFlow {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "authorizationUrl"
    )]
    pub authorization_url: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none", rename = "tokenUrl")]
    pub token_url: Option<String>,

    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "refreshUrl"
    )]
    pub refresh_url: Option<String>,

    #[serde(default)]
    pub scopes: BTreeMap<String, String>,
}

/// OAuth2 flows container for [`SecurityScheme::OAuth2`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OAuthFlows {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "authorizationCode"
    )]
    pub authorization_code: Option<OAuthFlow>,

    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "clientCredentials"
    )]
    pub client_credentials: Option<OAuthFlow>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implicit: Option<OAuthFlow>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<OAuthFlow>,
}

/// OpenAPI 3.1 `securityScheme` object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum SecurityScheme {
    /// HTTP authentication (`bearer`, `basic`, etc.).
    #[serde(rename = "http")]
    Http {
        scheme: String,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            rename = "bearerFormat"
        )]
        bearer_format: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },

    /// API key authentication passed in a header, query string, or cookie.
    #[serde(rename = "apiKey")]
    ApiKey {
        name: String,
        #[serde(rename = "in")]
        location: ApiKeyLocation,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },

    /// OAuth 2.0 security scheme.
    #[serde(rename = "oauth2")]
    OAuth2 {
        flows: Box<OAuthFlows>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },

    /// OpenID Connect Discovery security scheme.
    #[serde(rename = "openIdConnect")]
    OpenIdConnect {
        #[serde(rename = "openIdConnectUrl")]
        open_id_connect_url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },
}

impl SecurityScheme {
    /// Creates an HTTP Bearer authentication scheme (`type: "http", scheme: "bearer"`).
    #[must_use]
    pub fn bearer(bearer_format: Option<&str>) -> Self {
        Self::http("bearer", bearer_format)
    }

    /// Creates a generic HTTP authentication scheme (e.g. `"basic"` or `"bearer"`).
    #[must_use]
    pub fn http(scheme: impl Into<String>, bearer_format: Option<&str>) -> Self {
        Self::Http {
            scheme: scheme.into(),
            bearer_format: bearer_format.map(ToOwned::to_owned),
            description: None,
        }
    }

    /// Creates an API key security scheme sent via HTTP header (`type: "apiKey", in: "header"`).
    #[must_use]
    pub fn api_key_header(header_name: &str) -> Self {
        Self::ApiKey {
            name: header_name.to_owned(),
            location: ApiKeyLocation::Header,
            description: None,
        }
    }

    /// Creates an API key security scheme sent via query parameter (`type: "apiKey", in: "query"`).
    #[must_use]
    pub fn api_key_query(param_name: &str) -> Self {
        Self::ApiKey {
            name: param_name.to_owned(),
            location: ApiKeyLocation::Query,
            description: None,
        }
    }

    /// Creates an API key security scheme sent via cookie (`type: "apiKey", in: "cookie"`).
    #[must_use]
    pub fn api_key_cookie(cookie_name: &str) -> Self {
        Self::ApiKey {
            name: cookie_name.to_owned(),
            location: ApiKeyLocation::Cookie,
            description: None,
        }
    }

    /// Creates an OAuth 2.0 Authorization Code security scheme.
    #[must_use]
    pub fn oauth2_authorization_code<I, K, V>(
        authorization_url: impl Into<String>,
        token_url: impl Into<String>,
        scopes: I,
    ) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let scope_map: BTreeMap<String, String> = scopes
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        Self::OAuth2 {
            flows: Box::new(OAuthFlows {
                authorization_code: Some(OAuthFlow {
                    authorization_url: Some(authorization_url.into()),
                    token_url: Some(token_url.into()),
                    refresh_url: None,
                    scopes: scope_map,
                }),
                ..OAuthFlows::default()
            }),
            description: None,
        }
    }

    /// Sets a human-readable description on the security scheme.
    #[must_use]
    pub fn description(mut self, text: impl Into<String>) -> Self {
        let value = Some(text.into());
        match &mut self {
            Self::Http { description, .. }
            | Self::ApiKey { description, .. }
            | Self::OAuth2 { description, .. }
            | Self::OpenIdConnect { description, .. } => {
                *description = value;
            }
        }
        self
    }
}

fn is_valid_openapi_3_1_version(version: &str) -> bool {
    if version != version.trim() {
        return false;
    }
    let Some(patch) = version.strip_prefix("3.1.") else {
        return false;
    };
    !patch.is_empty()
        && patch.bytes().all(|b| b.is_ascii_digit())
        && (patch.len() == 1 || !patch.starts_with('0'))
}

fn valid_component_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn is_valid_response_status_key(key: &str) -> bool {
    if key == "default" {
        return true;
    }
    let bytes = key.as_bytes();
    if bytes.len() != 3 {
        return false;
    }
    if matches!(bytes[0], b'1'..=b'5') && bytes[1] == b'X' && bytes[2] == b'X' {
        return true;
    }
    matches!(bytes[0], b'1'..=b'5')
        && bytes[1].is_ascii_digit()
        && bytes[2].is_ascii_digit()
}

fn extract_path_template_params(path: &str) -> Result<BTreeSet<String>, OpenApiError> {
    let mut params = BTreeSet::new();
    let mut chars = path.char_indices().peekable();
    while let Some((_, ch)) = chars.next() {
        if ch == '}' {
            return Err(OpenApiError::InvalidPath {
                path: path.to_owned(),
            });
        }
        if ch == '{' {
            let mut name = String::new();
            let mut closed = false;
            for (_, inner) in chars.by_ref() {
                if inner == '{' {
                    return Err(OpenApiError::InvalidPath {
                        path: path.to_owned(),
                    });
                }
                if inner == '}' {
                    closed = true;
                    break;
                }
                name.push(inner);
            }
            if !closed || name.is_empty() || !params.insert(name) {
                return Err(OpenApiError::InvalidPath {
                    path: path.to_owned(),
                });
            }
        }
    }
    Ok(params)
}

fn validate_parameter_list(
    path: &str,
    method: &str,
    params: &[Parameter],
    template_params: &BTreeSet<String>,
) -> Result<(), OpenApiError> {
    let mut seen: BTreeSet<(&str, ParameterLocation)> = BTreeSet::new();
    for param in params {
        if param.name.trim().is_empty() {
            return Err(OpenApiError::InvalidOperation {
                path: path.to_owned(),
                method: method.to_owned(),
                reason: "parameter name must not be empty.".to_owned(),
            });
        }
        if !seen.insert((param.name.as_str(), param.location)) {
            return Err(OpenApiError::InvalidOperation {
                path: path.to_owned(),
                method: method.to_owned(),
                reason: format!("duplicate parameter '{}' in {:?}.", param.name, param.location),
            });
        }
        if param.location == ParameterLocation::Path {
            if !param.required {
                return Err(OpenApiError::InvalidOperation {
                    path: path.to_owned(),
                    method: method.to_owned(),
                    reason: format!("path parameter '{}' must have required=true.", param.name),
                });
            }
            if !template_params.contains(&param.name) {
                return Err(OpenApiError::InvalidOperation {
                    path: path.to_owned(),
                    method: method.to_owned(),
                    reason: format!(
                        "path parameter '{}' is not present in path template '{path}'.",
                        param.name
                    ),
                });
            }
        }
    }
    Ok(())
}
