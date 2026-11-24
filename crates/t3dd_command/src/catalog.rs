//! The catalogue (`t3dd.catalog.v1`, docs/design/commandes.md §3.12): built once when the
//! registry is frozen, kept as bytes. Describing a command serves bytes already made; the
//! counter `catalog_builds` proves it is never rebuilt on demand. Its fingerprint is the
//! hash of its form without texts, so that a shipped game without texts and the catalogue
//! with texts of the same version share it. The OpenAPI 3.1 form of the routes of the tool
//! comes from the same writer of schemas.

use serde_json::{Map, Value, json};
use t3dd_collections::ContentHash;

use crate::decl::{CommandDecl, Effect};
use crate::schema::{SchemaStyle, envelope_schema, nested_schema, schema_of};

/// The identifier of the format of the catalogue.
pub const CATALOG_FORMAT: &str = "t3dd.catalog.v1";

/// The level of API of this registry's general contract: a name, a code, a field never
/// change meaning within a level.
pub const API_LEVEL: u32 = 1;

/// The module label of a command of the foundation or of the tool, which belongs to no module:
/// the same on every surface (the tags of OpenAPI and of the manual UTCP).
pub const CORE_MODULE_LABEL: &str = "core";

/// One command, as the catalogue sees it.
pub(crate) struct CatalogEntry<'a> {
    pub(crate) decl: &'static CommandDecl,
    pub(crate) module: Option<&'a str>,
}

/// The frozen catalogue.
pub struct Catalog {
    /// The compact index: name, summary, class, phase, module, per command.
    pub index: Vec<u8>,
    /// The whole catalogue.
    pub full: Vec<u8>,
    /// The description of each command, in the order of the registry.
    pub(crate) describe: Vec<Vec<u8>>,
    /// The fingerprint of the form without texts.
    pub fingerprint: ContentHash,
    /// Whether the explanations are there (`texts: present`).
    pub texts: bool,
}

/// Whether the explanations of the reflection are compiled in: the level "texts" of the
/// shipped output (option `descriptions` of `t3dd_reflect`).
pub fn texts_present() -> bool {
    t3dd_reflect::FieldTexts::documented("present")
        .doc()
        .is_some()
}

/// The description of one command, as JSON.
pub(crate) fn describe(entry: &CatalogEntry<'_>, texts: bool) -> Value {
    let decl = entry.decl;
    let mut map = Map::new();
    map.insert("name".to_owned(), Value::from(decl.name));
    map.insert("title".to_owned(), Value::from(decl.title));
    if texts {
        map.insert("summary".to_owned(), Value::from(decl.summary));
        if !decl.details.is_empty() {
            map.insert("details".to_owned(), Value::from(decl.details));
        }
    }
    map.insert("effect".to_owned(), Value::from(decl.effect().as_str()));
    map.insert("phase".to_owned(), Value::from(decl.phase.as_str()));
    map.insert("scope".to_owned(), Value::from(decl.scope.as_str()));
    map.insert(
        "module".to_owned(),
        entry.module.map_or(Value::Null, Value::from),
    );
    map.insert("undo".to_owned(), Value::from(decl.undo.as_str()));
    map.insert("idempotent".to_owned(), Value::from(decl.idempotent));
    map.insert("admin".to_owned(), Value::from(decl.admin));
    map.insert("alloc_free".to_owned(), Value::from(decl.alloc_free));
    map.insert(
        "play".to_owned(),
        Value::from(match decl.play {
            crate::decl::PlayKind::None => "none",
            crate::decl::PlayKind::Input => "input",
        }),
    );
    map.insert(
        "requires".to_owned(),
        Value::from(decl.requires.names().collect::<Vec<_>>()),
    );
    map.insert(
        "errors".to_owned(),
        Value::from(
            decl.errors
                .iter()
                .map(|code| code.as_str())
                .collect::<Vec<_>>(),
        ),
    );
    map.insert(
        "examples".to_owned(),
        Value::from(
            decl.examples
                .iter()
                .map(|example| {
                    json!({
                        "args": serde_json::from_str::<Value>(example.args).unwrap_or(Value::Null),
                        "result": example.result.and_then(|result| serde_json::from_str::<Value>(result).ok()),
                    })
                })
                .collect::<Vec<_>>(),
        ),
    );
    map.insert("since".to_owned(), Value::from(decl.since));
    if let Some(deprecated) = decl.deprecated {
        map.insert(
            "deprecated".to_owned(),
            json!({"replaced_by": deprecated.replaced_by, "until": deprecated.until}),
        );
    }
    if decl.phase == crate::decl::Phase::Background {
        map.insert("priority".to_owned(), Value::from(decl.priority.as_str()));
        map.insert("resumable".to_owned(), Value::from(decl.resumable.as_str()));
    }
    if let Some(gesture) = decl.gesture {
        map.insert("gesture".to_owned(), Value::from(gesture));
    }
    let mut input = crate::schema::args_schema_of(decl.args, SchemaStyle { texts });
    crate::batch::nested_args_in_schema(decl, &mut input);
    map.insert("input_schema".to_owned(), input);
    map.insert(
        "result_schema".to_owned(),
        schema_of(decl.result, SchemaStyle { texts }),
    );
    map.insert("hints".to_owned(), mcp_hints(decl));
    Value::Object(map)
}

/// The hints of MCP, every one set explicitly (MCP takes `destructiveHint` and
/// `openWorldHint` true by default).
fn mcp_hints(decl: &CommandDecl) -> Value {
    let effect = decl.effect();
    json!({
        "readOnlyHint": effect == Effect::Observe,
        "idempotentHint": effect == Effect::Observe || decl.idempotent,
        "destructiveHint": effect == Effect::Destroy
            || (effect == Effect::External && decl.destructive),
        "openWorldHint": effect == Effect::External,
    })
}

/// Builds the catalogue of `entries`, in their order (the order of names).
pub(crate) fn build(entries: &[CatalogEntry<'_>], modules: &[&str]) -> Catalog {
    let texts = texts_present();
    let mut describe_bytes = Vec::with_capacity(entries.len());
    let mut commands = Vec::with_capacity(entries.len());
    let mut textless = Vec::with_capacity(entries.len());
    let mut index = Vec::with_capacity(entries.len());
    for entry in entries {
        let full = describe(entry, texts);
        describe_bytes.push(serde_json::to_vec(&full).unwrap_or_default());
        // Without texts, the full description is already the form the fingerprint reads.
        textless.push(if texts {
            describe(entry, false)
        } else {
            full.clone()
        });
        index.push(json!({
            "name": entry.decl.name,
            "summary": if texts { entry.decl.summary } else { "" },
            "effect": entry.decl.effect().as_str(),
            "phase": entry.decl.phase.as_str(),
            "module": entry.module,
        }));
        commands.push(full);
    }
    let fingerprint_source = json!({
        "format": CATALOG_FORMAT,
        "api_level": API_LEVEL,
        "modules": modules,
        "commands": textless,
    });
    let fingerprint = ContentHash::of(&serde_json::to_vec(&fingerprint_source).unwrap_or_default());
    let full = json!({
        "format": CATALOG_FORMAT,
        "api_level": API_LEVEL,
        "fingerprint": fingerprint.to_string(),
        "texts": if texts { "present" } else { "absent" },
        "modules": modules,
        "commands": commands,
    });
    let index = json!({
        "format": CATALOG_FORMAT,
        "api_level": API_LEVEL,
        "fingerprint": fingerprint.to_string(),
        "texts": if texts { "present" } else { "absent" },
        "commands": index,
    });
    Catalog {
        index: serde_json::to_vec(&index).unwrap_or_default(),
        full: serde_json::to_vec(&full).unwrap_or_default(),
        describe: describe_bytes,
        fingerprint,
        texts,
    }
}

/// The catalogue as OpenAPI 3.1: the routes of the tool (`POST /v1/commands/<name>`), their
/// bodies and the envelope, from the same writer of schemas. A pure function. The document
/// declares the dialect once (`jsonSchemaDialect`): no schema nested in it carries `$schema`.
pub fn catalog_to_openapi(catalog_full: &[u8]) -> Result<Vec<u8>, serde_json::Error> {
    let catalog: Value = serde_json::from_slice(catalog_full)?;
    let mut paths = Map::new();
    if let Some(commands) = catalog["commands"].as_array() {
        for command in commands {
            let Some(name) = command["name"].as_str() else {
                continue;
            };
            let result = command["result_schema"].clone();
            let mut operation = Map::new();
            operation.insert("operationId".to_owned(), Value::from(name));
            if let Some(summary) = command["summary"].as_str() {
                operation.insert("summary".to_owned(), Value::from(summary));
            }
            operation.insert(
                "tags".to_owned(),
                json!([
                    command["module"].as_str().unwrap_or(CORE_MODULE_LABEL),
                    command["effect"]
                ]),
            );
            operation.insert(
                "parameters".to_owned(),
                json!([{"name": "dry_run", "in": "query", "required": false, "schema": {"type": "boolean"}}]),
            );
            operation.insert(
                "requestBody".to_owned(),
                json!({
                    "required": true,
                    // The body is the arguments themselves, as the template `http` of the
                    // manual UTCP sends them (`body_field: args`).
                    "content": {"application/json": {
                        "schema": nested_schema(command["input_schema"].clone())
                    }}
                }),
            );
            operation.insert(
                "responses".to_owned(),
                json!({"200": {
                    "description": "the envelope t3dd.result.v1",
                    "content": {"application/json": {"schema": nested_schema(envelope_schema(result))}}
                }}),
            );
            paths.insert(
                format!("/v1/commands/{name}"),
                json!({"post": Value::Object(operation)}),
            );
        }
    }
    let document = json!({
        "openapi": "3.1.0",
        "jsonSchemaDialect": crate::schema::SCHEMA_DIALECT,
        "info": {
            "title": "t3dd commands",
            "version": catalog["fingerprint"].as_str().unwrap_or_default(),
        },
        "servers": [{"url": "http://127.0.0.1"}],
        "security": [{"bearer": []}],
        "components": {"securitySchemes": {"bearer": {"type": "http", "scheme": "bearer"}}},
        "paths": paths,
    });
    serde_json::to_vec(&document)
}
