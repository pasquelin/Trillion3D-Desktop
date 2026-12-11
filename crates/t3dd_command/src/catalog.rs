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

/// Fixed (format): the level of API of this registry's general contract, written in the
/// catalogue: a name, a code, a field never change meaning within a level.
pub const API_LEVEL: u32 = 1;

/// The module label of a command of the foundation or of the tool, which belongs to no module:
/// the same on every surface (the tags of OpenAPI and of the manual UTCP).
pub const CORE_MODULE_LABEL: &str = "core";

/// The route of the commands on the HTTP server of the tool, followed by the name of a command
/// (`POST /v1/commands/<name>`): the same in the OpenAPI form and in the manual UTCP.
pub const COMMANDS_ROUTE: &str = "/v1/commands/";

/// The query parameter of the route of a command that asks for a dry run.
pub const DRY_RUN_PARAMETER: &str = "dry_run";

/// The media type of the arguments and of the envelope on the routes of the commands.
pub const JSON_MEDIA_TYPE: &str = "application/json";

/// One command of the full catalogue, as its readers read it: its fields borrowed, read here,
/// beside their writer (`describe`), so that no surface spells their keys. A field the entry
/// does not hold reads `None`. Its two schemas are moved out first, by
/// [`CatalogSchema::take`].
#[derive(Clone, Copy, Debug)]
pub struct CatalogCommand<'a> {
    /// Its name.
    pub name: Option<&'a str>,
    /// Its title.
    pub title: Option<&'a str>,
    /// Its summary: `None` in a catalogue without texts.
    pub summary: Option<&'a str>,
    /// Its details: `None` when it has none, or in a catalogue without texts.
    pub details: Option<&'a str>,
    /// Its class of effect.
    pub effect: Option<&'a str>,
    /// Its way of undoing.
    pub undo: Option<&'a str>,
    /// Its module: `None` for a command of the foundation or of the tool.
    pub module: Option<&'a str>,
    /// Whether it needs the scope `admin`.
    pub admin: bool,
    /// Its replacement, when it is a former name.
    pub deprecated: Option<CatalogDeprecation<'a>>,
}

/// The replacement of a former name, as the catalogue gives it.
#[derive(Clone, Copy, Debug)]
pub struct CatalogDeprecation<'a> {
    /// The command to call instead.
    pub replaced_by: &'a str,
    /// The end of the level at which the former name goes.
    pub until: Option<&'a str>,
}

impl<'a> CatalogCommand<'a> {
    /// The name of `command`, one entry of the list of the full catalogue, read alone: for the
    /// reader that needs no other field of an entry it does not turn into a tool.
    pub fn name_of(command: &'a Value) -> Option<&'a str> {
        command[NAME_KEY].as_str()
    }

    /// Reads `command`, one entry of the list of the full catalogue.
    pub fn read(command: &'a Value) -> Self {
        let text = |key: &str| command[key].as_str();
        let deprecated = &command[DEPRECATED_KEY];
        Self {
            name: Self::name_of(command),
            title: text(TITLE_KEY),
            summary: text(SUMMARY_KEY),
            details: text(DETAILS_KEY),
            effect: text(EFFECT_KEY),
            undo: text(UNDO_KEY),
            module: text(MODULE_KEY),
            admin: command[ADMIN_KEY] == true,
            deprecated: deprecated[REPLACED_BY_KEY].as_str().map(|replaced_by| {
                CatalogDeprecation {
                    replaced_by,
                    until: deprecated[UNTIL_KEY].as_str(),
                }
            }),
        }
    }

    /// Writes the head of the description of its tool, the same on every surface: its summary,
    /// not empty, followed by a blank line, then the rest of the head
    /// (`write_description_details`). Each surface writes the rest.
    pub fn write_description_head(&self, out: &mut String) {
        if let Some(summary) = self.summary.filter(|summary| !summary.is_empty()) {
            out.push_str(summary);
            out.push_str("\n\n");
        }
        self.write_description_details(out);
    }

    /// Writes the head of the description without its summary, for a surface that gives the
    /// summary in a field of its own (OpenAPI): its details, not empty, followed by a blank
    /// line, then, for a former name, what replaces it and when the name goes.
    pub fn write_description_details(&self, out: &mut String) {
        if let Some(details) = self.details.filter(|details| !details.is_empty()) {
            out.push_str(details);
            out.push_str("\n\n");
        }
        if let Some(deprecated) = self.deprecated {
            out.push_str("Deprecated: call ");
            out.push_str(deprecated.replaced_by);
            out.push_str(" instead");
            if let Some(until) = deprecated.until {
                out.push_str("; this name goes at the end of ");
                out.push_str(until);
            }
            out.push_str(".\n\n");
        }
    }
}

/// One of the two schemas of a command of the catalogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogSchema {
    /// The schema of its arguments.
    Input,
    /// The schema of its result.
    Result,
}

impl CatalogSchema {
    /// The key of the schema in an entry of the catalogue.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Input => "input_schema",
            Self::Result => "result_schema",
        }
    }

    /// The schema of `command`, moved out of it: `None` when the entry has none.
    pub fn take(self, command: &mut Value) -> Option<Value> {
        command.get_mut(self.key()).map(Value::take)
    }
}

/// The keys of an entry of the catalogue that its writer and its reader both name.
const NAME_KEY: &str = "name";
const TITLE_KEY: &str = "title";
const SUMMARY_KEY: &str = "summary";
const DETAILS_KEY: &str = "details";
const EFFECT_KEY: &str = "effect";
const UNDO_KEY: &str = "undo";
const MODULE_KEY: &str = "module";
const ADMIN_KEY: &str = "admin";
const DEPRECATED_KEY: &str = "deprecated";
const REPLACED_BY_KEY: &str = "replaced_by";
const UNTIL_KEY: &str = "until";

/// The key of the list of the commands in a catalogue, written and read here.
const COMMANDS_KEY: &str = "commands";

/// The key of the hints of MCP in an entry of the catalogue.
const HINTS_KEY: &str = "hints";

/// The hints of MCP of `command`, moved out of it like its schemas: empty when the entry has
/// none.
pub fn take_catalog_hints(command: &mut Value) -> Map<String, Value> {
    match command.get_mut(HINTS_KEY).map(Value::take) {
        Some(Value::Object(hints)) => hints,
        _ => Map::new(),
    }
}

/// The list of the commands of a full catalogue, moved out of it: `None` when it holds none.
pub fn take_catalog_commands(catalog: &mut Value) -> Option<Vec<Value>> {
    match catalog.get_mut(COMMANDS_KEY).map(Value::take) {
        Some(Value::Array(commands)) => Some(commands),
        _ => None,
    }
}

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
    map.insert(NAME_KEY.to_owned(), Value::from(decl.name));
    map.insert(TITLE_KEY.to_owned(), Value::from(decl.title));
    if texts {
        map.insert(SUMMARY_KEY.to_owned(), Value::from(decl.summary));
        if !decl.details.is_empty() {
            map.insert(DETAILS_KEY.to_owned(), Value::from(decl.details));
        }
    }
    map.insert(EFFECT_KEY.to_owned(), Value::from(decl.effect().as_str()));
    map.insert("phase".to_owned(), Value::from(decl.phase.as_str()));
    map.insert("scope".to_owned(), Value::from(decl.scope.as_str()));
    map.insert(
        MODULE_KEY.to_owned(),
        entry.module.map_or(Value::Null, Value::from),
    );
    map.insert(UNDO_KEY.to_owned(), Value::from(decl.undo.as_str()));
    map.insert("idempotent".to_owned(), Value::from(decl.idempotent));
    map.insert(ADMIN_KEY.to_owned(), Value::from(decl.admin));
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
            DEPRECATED_KEY.to_owned(),
            json!({(REPLACED_BY_KEY): deprecated.replaced_by, (UNTIL_KEY): deprecated.until}),
        );
    }
    if decl.phase == crate::decl::Phase::Background {
        map.insert("priority".to_owned(), Value::from(decl.priority.as_str()));
        map.insert("resumable".to_owned(), Value::from(decl.resumable.as_str()));
    }
    if let Some(gesture) = decl.gesture {
        map.insert("gesture".to_owned(), Value::from(gesture));
    }
    let input = crate::schema::args_schema_of(decl, SchemaStyle { texts });
    map.insert(CatalogSchema::Input.key().to_owned(), input);
    map.insert(
        CatalogSchema::Result.key().to_owned(),
        schema_of(decl.result, SchemaStyle { texts }),
    );
    map.insert(HINTS_KEY.to_owned(), mcp_hints(decl));
    Value::Object(map)
}

/// The hints of MCP, every one set explicitly (MCP takes `destructiveHint` and
/// `openWorldHint` true by default). They say what the tool does, the class who confirms it: an
/// `observe` command that opens or ends a state of its connection (`connection_state`) is not
/// read only, and is idempotent only when declared so; `destructive` is declared only where the
/// registry admits it (an `external` command, or one of `connection_state`).
fn mcp_hints(decl: &CommandDecl) -> Value {
    let effect = decl.effect();
    let read_only = effect == Effect::Observe && !decl.connection_state;
    json!({
        "readOnlyHint": read_only,
        "idempotentHint": read_only || decl.idempotent,
        "destructiveHint": effect == Effect::Destroy || decl.destructive,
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
        (COMMANDS_KEY): textless,
    });
    let fingerprint = ContentHash::of(&serde_json::to_vec(&fingerprint_source).unwrap_or_default());
    let full = json!({
        "format": CATALOG_FORMAT,
        "api_level": API_LEVEL,
        "fingerprint": fingerprint.to_string(),
        "texts": if texts { "present" } else { "absent" },
        "modules": modules,
        (COMMANDS_KEY): commands,
    });
    let index = json!({
        "format": CATALOG_FORMAT,
        "api_level": API_LEVEL,
        "fingerprint": fingerprint.to_string(),
        "texts": if texts { "present" } else { "absent" },
        (COMMANDS_KEY): index,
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
    let mut catalog: Value = serde_json::from_slice(catalog_full)?;
    let mut paths = Map::new();
    for mut command in take_catalog_commands(&mut catalog).unwrap_or_default() {
        let input = CatalogSchema::Input.take(&mut command).unwrap_or_default();
        let result = CatalogSchema::Result.take(&mut command).unwrap_or_default();
        let entry = CatalogCommand::read(&command);
        let Some(name) = entry.name else {
            continue;
        };
        let mut operation = Map::new();
        operation.insert("operationId".to_owned(), Value::from(name));
        if let Some(summary) = entry.summary {
            operation.insert("summary".to_owned(), Value::from(summary));
        }
        // The rest of the head the other surfaces give, the summary given once, above: the
        // details, and what replaces a former name.
        let mut description = String::new();
        entry.write_description_details(&mut description);
        let description = description.trim_end();
        if !description.is_empty() {
            operation.insert("description".to_owned(), Value::from(description));
        }
        if entry.deprecated.is_some() {
            operation.insert("deprecated".to_owned(), Value::from(true));
        }
        operation.insert(
            "tags".to_owned(),
            json!([entry.module.unwrap_or(CORE_MODULE_LABEL), entry.effect]),
        );
        operation.insert(
            "parameters".to_owned(),
            json!([{"name": DRY_RUN_PARAMETER, "in": "query", "required": false, "schema": {"type": "boolean"}}]),
        );
        operation.insert(
            "requestBody".to_owned(),
            json!({
                "required": true,
                // The body is the arguments themselves, as the template `http` of the
                // manual UTCP sends them (`body_field: args`).
                "content": {JSON_MEDIA_TYPE: {
                    "schema": nested_schema(input)
                }}
            }),
        );
        operation.insert(
            "responses".to_owned(),
            json!({"200": {
                "description": "the envelope t3dd.result.v1",
                "content": {JSON_MEDIA_TYPE: {"schema": nested_schema(envelope_schema(result))}}
            }}),
        );
        paths.insert(
            format!("{COMMANDS_ROUTE}{name}"),
            json!({"post": Value::Object(operation)}),
        );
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
