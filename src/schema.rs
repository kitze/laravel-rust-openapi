//! Convenience JSON Schema (2020-12 / OpenAPI 3.1) builders returning [`serde_json::Value`].
//!
//! OpenAPI 3.1 aligns directly with JSON Schema 2020-12, so nullable fields are expressed via
//! type arrays such as `{"type": ["string", "null"]}` (or `anyOf` for `$ref` schemas).

use std::collections::HashSet;

use serde_json::{Map, Value, json};

/// Builds a `{"type": "string"}` schema.
#[must_use]
pub fn string() -> Value {
    json!({ "type": "string" })
}

/// Builds a `{"type": "string", "format": format}` schema (e.g. `"uuid"`, `"email"`, `"date-time"`).
#[must_use]
pub fn string_format(format: &str) -> Value {
    json!({ "type": "string", "format": format })
}

/// Builds a `{"type": "integer"}` schema.
#[must_use]
pub fn integer() -> Value {
    json!({ "type": "integer" })
}

/// Builds a `{"type": "integer", "format": format}` schema (e.g. `"int32"`, `"int64"`).
#[must_use]
pub fn integer_format(format: &str) -> Value {
    json!({ "type": "integer", "format": format })
}

/// Builds a `{"type": "number"}` schema.
#[must_use]
pub fn number() -> Value {
    json!({ "type": "number" })
}

/// Builds a `{"type": "boolean"}` schema.
#[must_use]
pub fn boolean() -> Value {
    json!({ "type": "boolean" })
}

/// Builds a `{"type": "null"}` schema.
#[must_use]
pub fn null() -> Value {
    json!({ "type": "null" })
}

/// Builds an array schema: `{"type": "array", "items": items}`.
#[must_use]
pub fn array(items: Value) -> Value {
    json!({
        "type": "array",
        "items": items,
    })
}

/// Builds a JSON Reference schema: `{"$ref": ref_path}` (for example `"#/components/schemas/User"`).
#[must_use]
pub fn reference(ref_path: &str) -> Value {
    json!({ "$ref": ref_path })
}

/// Shorthand for referencing a named component schema: `{"$ref": "#/components/schemas/<name>"}`.
#[must_use]
pub fn schema_ref(name: &str) -> Value {
    reference(&format!("#/components/schemas/{name}"))
}

/// Builds a string enum schema: `{"type": "string", "enum": [...]}`.
#[must_use]
pub fn enum_strings<I, S>(values: I) -> Value
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let items: Vec<Value> = values
        .into_iter()
        .map(|value| Value::String(value.into()))
        .collect();
    json!({
        "type": "string",
        "enum": items,
    })
}

/// Builds an object schema with `properties` and optional `required` field names.
///
/// ```
/// use laravel_rust_openapi::schema;
///
/// let user = schema::object(
///     [
///         ("id", schema::string()),
///         ("bio", schema::nullable(schema::string())),
///     ],
///     ["id"],
/// );
/// assert_eq!(user["type"], "object");
/// assert_eq!(user["required"], serde_json::json!(["id"]));
/// ```
#[must_use]
pub fn object<P, K, R, RK>(properties: P, required: R) -> Value
where
    P: IntoIterator<Item = (K, Value)>,
    K: Into<String>,
    R: IntoIterator<Item = RK>,
    RK: Into<String>,
{
    let mut props = Map::new();
    for (name, schema) in properties {
        props.insert(name.into(), schema);
    }

    let mut seen_required = HashSet::new();
    let req: Vec<Value> = required
        .into_iter()
        .map(Into::into)
        .filter(|name: &String| seen_required.insert(name.clone()))
        .map(Value::String)
        .collect();

    let mut obj = Map::new();
    obj.insert("type".to_owned(), Value::String("object".to_owned()));
    obj.insert("properties".to_owned(), Value::Object(props));
    if !req.is_empty() {
        obj.insert("required".to_owned(), Value::Array(req));
    }
    Value::Object(obj)
}

/// Builds an object schema where all properties are optional.
#[must_use]
pub fn object_optional<P, K>(properties: P) -> Value
where
    P: IntoIterator<Item = (K, Value)>,
    K: Into<String>,
{
    object(properties, std::iter::empty::<&str>())
}

/// Builds a dictionary/map schema: `{"type": "object", "additionalProperties": value_schema}`.
#[must_use]
pub fn map(value_schema: Value) -> Value {
    json!({
        "type": "object",
        "additionalProperties": value_schema,
    })
}

/// Makes an OpenAPI 3.1 schema nullable.
///
/// - For simple typed schemas like `{"type": "string"}`, produces `{"type": ["string", "null"]}`.
/// - For existing type arrays (without `enum`, `const`, or combinators), appends `"null"` if not
///   already present.
/// - For `$ref`, `enum`, `const`, or combinator schemas (where widening `"type"` alone would still
///   reject `null` under JSON Schema 2020-12), wraps them in `{"anyOf": [schema, {"type": "null"}]}`
///   idempotently.
#[must_use]
pub fn nullable(mut schema: Value) -> Value {
    if let Value::Object(ref mut obj) = schema {
        // Idempotent shortcut ONLY when the object is a bare `{"anyOf": [...]}` wrapper with no
        // sibling validation keywords that could still reject `null`.
        if obj.len() == 1
            && let Some(Value::Array(any_of)) = obj.get("anyOf")
            && any_of.iter().any(|branch| {
                branch.as_object().is_some_and(|m| {
                    m.len() == 1 && m.get("type") == Some(&Value::String("null".to_owned()))
                })
            })
        {
            return schema;
        }

        let has_restricting_keyword = [
            "enum",
            "const",
            "$ref",
            "$dynamicRef",
            "anyOf",
            "oneOf",
            "allOf",
            "not",
            "if",
            "then",
            "else",
            "dependentSchemas",
        ]
        .iter()
        .any(|key| obj.contains_key(*key));

        if !has_restricting_keyword && let Some(ty) = obj.get_mut("type") {
            match ty {
                Value::String(existing) => {
                    if existing != "null" {
                        let primary = existing.clone();
                        *ty = Value::Array(vec![
                            Value::String(primary),
                            Value::String("null".to_owned()),
                        ]);
                    }
                    return schema;
                }
                Value::Array(items) => {
                    if !items.iter().any(|item| item.as_str() == Some("null")) {
                        items.push(Value::String("null".to_owned()));
                    }
                    return schema;
                }
                _ => {}
            }
        }
    }

    json!({
        "anyOf": [schema, { "type": "null" }],
    })
}

/// Attaches a `"description"` field to an object-shaped schema.
#[must_use]
pub fn with_description(mut schema: Value, description: impl Into<String>) -> Value {
    if let Value::Object(ref mut obj) = schema {
        obj.insert("description".to_owned(), Value::String(description.into()));
    }
    schema
}

/// Attaches an `"example"` value to an object-shaped schema.
#[must_use]
pub fn with_example(mut schema: Value, example: Value) -> Value {
    if let Value::Object(ref mut obj) = schema {
        obj.insert("example".to_owned(), example);
    }
    schema
}
