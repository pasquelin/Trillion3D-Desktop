//! The catalogue (`t3dd.catalog.v1`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12): built once when the
//! registry is frozen, kept as bytes. Describing a command serves bytes already made; the
//! counter `catalog_builds` proves it is never rebuilt on demand. Its fingerprint is the
//! hash of its form without texts, so that a shipped game without texts and the catalogue
//! with texts of the same version share it. The OpenAPI 3.1 form of the routes of the tool
//! comes from the same writer of schemas.

use core::borrow::Borrow;

use serde_json::{Map, Value, json};
use t3dd_collections::{ContentHash, ContentHasher};

use crate::decl::{CommandDecl, Effect, WayBack};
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
    /// What is lost by a command that nothing undoes: `None` for any other.
    pub cannot_be_undone: Option<&'a str>,
    /// Whether it loses the work of a person: she agrees to each call, never in advance.
    pub loses_work: bool,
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
            cannot_be_undone: (command[WAY_BACK_KEY][KIND_KEY] == NO_WAY_BACK).then(|| {
                command[WAY_BACK_KEY][REASON_KEY]
                    .as_str()
                    .unwrap_or_default()
            }),
            loses_work: command[WAY_BACK_KEY][LOSES_WORK_KEY] == true,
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
    /// line, then, for a command that nothing undoes, that mark and what is lost, and, for a
    /// former name, what replaces it and when the name goes.
    pub fn write_description_details(&self, out: &mut String) {
        if let Some(details) = self.details.filter(|details| !details.is_empty()) {
            out.push_str(details);
            out.push_str("\n\n");
        }
        if let Some(lost) = self.cannot_be_undone {
            crate::decl::write_cannot_be_undone(lost, out);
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
/// The key of the way back of a destructive command, in its entry as in the envelope of a call.
pub(crate) const WAY_BACK_KEY: &str = "way_back";
/// The keys and the words of a way back.
pub(crate) const KIND_KEY: &str = "kind";
pub(crate) const REASON_KEY: &str = "reason";
pub(crate) const LOSES_WORK_KEY: &str = "loses_work";
pub(crate) const COMMAND_KEY: &str = "command";
pub(crate) const WHILE_KEY: &str = "while";
/// The word of a command that nothing undoes.
pub(crate) const NO_WAY_BACK: &str = "none";
const ADMIN_KEY: &str = "admin";
const DEPRECATED_KEY: &str = "deprecated";
const REPLACED_BY_KEY: &str = "replaced_by";
const UNTIL_KEY: &str = "until";

/// The key of the phase in an entry of the catalogue, read by its index.
pub(crate) const PHASE_KEY: &str = "phase";

/// The key of the format of a catalogue, written by `assemble` and read by the federation.
pub(crate) const FORMAT_KEY: &str = "format";
/// The key of the level of API of a catalogue.
pub(crate) const API_LEVEL_KEY: &str = "api_level";
/// The key of the fingerprint of a catalogue.
const FINGERPRINT_KEY: &str = "fingerprint";
/// The key of the level of texts of a catalogue.
const TEXTS_KEY: &str = "texts";
/// The key of the modules of a catalogue.
const MODULES_KEY: &str = "modules";
/// The level of texts of a catalogue that holds them.
const TEXTS_PRESENT: &str = "present";
/// The level of texts of a catalogue that holds none.
const TEXTS_ABSENT: &str = "absent";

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
    match catalog.get_mut(Catalog::COMMANDS_KEY).map(Value::take) {
        Some(Value::Array(commands)) => Some(commands),
        _ => None,
    }
}

/// The form without texts of `entry`, an entry of a catalogue written by another program: its
/// summary and its details gone, and the documentation of each field of its two schemas
/// (`description`), so that the entry of a catalogue without texts and the same with texts read
/// alike, as the forms the writer of this crate makes without texts (`describe`).
#[cfg(feature = "federation")]
pub(crate) fn textless_entry(entry: &Value) -> Value {
    let mut bare = entry.clone();
    if let Some(map) = bare.as_object_mut() {
        map.shift_remove(SUMMARY_KEY);
        map.shift_remove(DETAILS_KEY);
        for schema in [CatalogSchema::Input, CatalogSchema::Result] {
            if let Some(schema) = map.get_mut(schema.key()) {
                strip_schema_texts(schema);
            }
        }
    }
    bare
}

/// Fixed (format): the keywords of JSON Schema 2020-12 whose value is a map of names to
/// schemas: the names are not keywords.
#[cfg(feature = "federation")]
const SCHEMA_NAME_MAPS: [&str; 4] = [
    "properties",
    "$defs",
    "patternProperties",
    "dependentSchemas",
];

/// Fixed (format): the keywords of JSON Schema 2020-12 whose value is data, never a schema.
#[cfg(feature = "federation")]
const SCHEMA_DATA_KEYWORDS: [&str; 4] = ["default", "const", "enum", "examples"];

/// Fixed (format): the keyword of the documentation of a field in a schema, written only with
/// texts (`SchemaStyle::texts`).
#[cfg(feature = "federation")]
const SCHEMA_DOC_KEYWORD: &str = "description";

/// Removes the documentation of every field of `schema`, walking its schemas, never its data
/// nor the names of its properties.
#[cfg(feature = "federation")]
fn strip_schema_texts(schema: &mut Value) {
    match schema {
        Value::Object(map) => {
            map.shift_remove(SCHEMA_DOC_KEYWORD);
            for (keyword, value) in map.iter_mut() {
                if SCHEMA_DATA_KEYWORDS.contains(&keyword.as_str()) {
                    continue;
                }
                if SCHEMA_NAME_MAPS.contains(&keyword.as_str()) {
                    if let Value::Object(named) = value {
                        named.values_mut().for_each(strip_schema_texts);
                    }
                } else {
                    strip_schema_texts(value);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(strip_schema_texts),
        _ => {}
    }
}

/// What the search reads of `entry`, an entry of a catalogue written by another program: its
/// name, its summary, its details and the arguments of its first example, as JSON.
#[cfg(feature = "federation")]
pub(crate) fn search_fields_of(entry: &Value) -> [String; crate::search::FIELDS] {
    let text = |key: &str| entry[key].as_str().unwrap_or_default().to_owned();
    let example = &entry[EXAMPLES_KEY][0][EXAMPLE_ARGS_KEY];
    [
        text(NAME_KEY),
        text(SUMMARY_KEY),
        text(DETAILS_KEY),
        if example.is_null() {
            String::new()
        } else {
            example.to_string()
        },
    ]
}

/// What the search reads of the declaration of a command of the host.
pub(crate) fn search_fields_of_decl(decl: &CommandDecl) -> [&'static str; crate::search::FIELDS] {
    [
        decl.name,
        decl.summary,
        decl.details,
        decl.examples.first().map_or("", |example| example.args),
    ]
}

/// The key of the examples of an entry of the catalogue.
const EXAMPLES_KEY: &str = "examples";
/// The key of the arguments of an example.
const EXAMPLE_ARGS_KEY: &str = "args";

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
    /// The description of each command, in the order of the registry; in the catalogue of
    /// today, of each command a provider inscribed alone, by its rank.
    pub(crate) describe: Vec<Vec<u8>>,
    /// The fingerprint of the form without texts.
    pub fingerprint: ContentHash,
    /// Whether the explanations are there (`texts: present`).
    pub texts: bool,
    /// The entry of the index of each command, encoded at the freeze: what each catalogue of
    /// today puts again as it is (empty in a catalogue of today).
    #[cfg(feature = "federation")]
    pub(crate) index_entries: Vec<Vec<u8>>,
    /// The form without texts of each command, encoded at the freeze, for the fingerprint of
    /// each catalogue of today (empty in a catalogue of today).
    #[cfg(feature = "federation")]
    pub(crate) textless: Vec<Vec<u8>>,
}

impl Catalog {
    /// The key of the list of the commands in a catalogue `t3dd.catalog.v1`, written here and
    /// read by a surface that walks a catalogue it fetched (the terminal of `t3dd`).
    pub const COMMANDS_KEY: &'static str = "commands";
}

/// Whether the explanations of the reflection are compiled in: the level "texts" of the
/// shipped output (option `descriptions` of `t3dd_reflect`).
pub fn texts_present() -> bool {
    t3dd_reflect::FieldTexts::documented("present")
        .doc()
        .is_some()
}

/// The way back of `decl` as its declaration says it: `null` when it takes nothing away.
fn way_back_of(decl: Option<&CommandDecl>) -> Value {
    match decl.and_then(|decl| decl.way_back) {
        None => Value::Null,
        Some(WayBack::Step) => json!({(KIND_KEY): "step"}),
        Some(WayBack::InResult) => json!({(KIND_KEY): "result"}),
        Some(WayBack::Command { command, when }) => {
            let mut way_back = json!({(KIND_KEY): "command", (COMMAND_KEY): command});
            if let Some(when) = when {
                way_back[WHILE_KEY] = Value::from(when);
            }
            way_back
        }
        Some(WayBack::Never { reason, loses_work }) => no_way_back(reason, loses_work),
    }
}

/// The mark « cannot be undone »: what is lost, and whether it is the work of a person.
fn no_way_back(reason: &str, loses_work: bool) -> Value {
    json!({(KIND_KEY): NO_WAY_BACK, (REASON_KEY): reason, (LOSES_WORK_KEY): loses_work})
}

/// How what a call took away comes back, as its handler said it: read after it applied.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum GivenWayBack {
    /// This command, with these arguments.
    Command { command: &'static str, args: Value },
    /// `backup.restore`, with the group of the copies the call kept, and one of its files.
    Copies { group: String, file: Option<String> },
    /// Nothing does: the condition of the way back did not hold.
    Never { reason: String, loses_work: bool },
    /// The call took nothing away.
    Nothing,
}

/// Where a call is when its way back is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WayBackAt {
    /// Before anything is applied: a dry run, a job under way. What the declaration says.
    Before,
    /// Applied; `stepped`, a step of undo was recorded.
    Applied { stepped: bool },
    /// Refused, failed or `unchanged`: nothing was taken away.
    Nothing,
}

/// The member `way_back` of the answer of a call of `decl` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md
/// §3.5.2): what its handler said, then what its declaration says. `null` for a command that is not
/// destructive, for a call that failed, and for one that took nothing away: no step recorded, no
/// command named.
pub(crate) fn way_back_answered(
    decl: Option<&CommandDecl>,
    given: Option<&GivenWayBack>,
    at: WayBackAt,
) -> Value {
    let said = decl.and_then(|decl| decl.way_back);
    match (said, given) {
        // What the declaration says for every call, whatever files it wrote on the way.
        (Some(WayBack::Never { reason, loses_work }), _) if at != WayBackAt::Nothing => {
            no_way_back(reason, loses_work)
        }
        (Some(WayBack::Step), _) if at == (WayBackAt::Applied { stepped: true }) => {
            json!({(KIND_KEY): "step"})
        }
        (_, Some(GivenWayBack::Command { command, args })) if at != WayBackAt::Nothing => {
            json!({(KIND_KEY): "command", (COMMAND_KEY): command, (EXAMPLE_ARGS_KEY): args})
        }
        (_, Some(GivenWayBack::Copies { group, file })) => json!({
            (KIND_KEY): "command",
            (COMMAND_KEY): crate::commands::BACKUP_RESTORE,
            (EXAMPLE_ARGS_KEY): {"path": file, "group": group},
        }),
        (_, Some(GivenWayBack::Never { reason, loses_work })) if at != WayBackAt::Nothing => {
            no_way_back(reason, *loses_work)
        }
        (_, Some(GivenWayBack::Nothing)) => Value::Null,
        (Some(WayBack::InResult), None) if at != WayBackAt::Nothing => way_back_of(decl),
        (_, None) if at == WayBackAt::Before => way_back_of(decl),
        _ => Value::Null,
    }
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
    map.insert(PHASE_KEY.to_owned(), Value::from(decl.phase.as_str()));
    map.insert("scope".to_owned(), Value::from(decl.scope.as_str()));
    map.insert(
        MODULE_KEY.to_owned(),
        entry.module.map_or(Value::Null, Value::from),
    );
    map.insert(UNDO_KEY.to_owned(), Value::from(decl.undo.as_str()));
    map.insert(WAY_BACK_KEY.to_owned(), way_back_of(Some(decl)));
    map.insert("idempotent".to_owned(), Value::from(decl.idempotent));
    map.insert(
        "connection_state".to_owned(),
        Value::from(decl.connection_state),
    );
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
        Value::from(decl.requires.words().collect::<Vec<_>>()),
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
        EXAMPLES_KEY.to_owned(),
        Value::from(
            decl.examples
                .iter()
                .map(|example| {
                    json!({
                        (EXAMPLE_ARGS_KEY): serde_json::from_str::<Value>(example.args).unwrap_or(Value::Null),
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
/// `openWorldHint` true by default). They say what the tool does, the class who confirms it.
fn mcp_hints(decl: &CommandDecl) -> Value {
    let effect = decl.effect();
    let read_only = effect == Effect::Observe && !decl.connection_state;
    json!({
        "readOnlyHint": read_only,
        "idempotentHint": read_only || decl.idempotent,
        "destructiveHint": decl.is_destructive(),
        "openWorldHint": effect == Effect::External,
    })
}

/// One command encoded once: its description with the texts the build holds, its entry of the
/// index, and its form without texts, which the fingerprint reads. A catalogue is written from
/// these bytes put end to end, never from values again (`write_catalog`).
pub(crate) struct Encoded {
    /// The description, as `command.describe` gives it.
    pub(crate) describe: Vec<u8>,
    /// Its entry of the compact index.
    index: Vec<u8>,
    /// The description without its texts.
    textless: Vec<u8>,
}

/// The encoding of the command described `full` (with the texts the build holds) and
/// `textless`; its entry of the index names no module when `of_no_module`.
fn encode(full: &Value, textless: &Value, of_no_module: bool) -> Encoded {
    let module = if of_no_module {
        &Value::Null
    } else {
        &full[MODULE_KEY]
    };
    let index = json!({
        (NAME_KEY): full[NAME_KEY],
        (SUMMARY_KEY): full[SUMMARY_KEY].as_str().unwrap_or_default(),
        (EFFECT_KEY): full[EFFECT_KEY],
        (PHASE_KEY): full[PHASE_KEY],
        (MODULE_KEY): module,
    });
    Encoded {
        describe: serde_json::to_vec(full).unwrap_or_default(),
        index: serde_json::to_vec(&index).unwrap_or_default(),
        textless: serde_json::to_vec(textless).unwrap_or_default(),
    }
}

/// A command a provider outside the host inscribed belongs to no module, on every surface (its
/// description, the whole catalogue, the index): its member `module` written `null`
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
#[cfg(feature = "federation")]
pub(crate) fn of_no_module(entry: &mut Value) {
    if let Some(map) = entry.as_object_mut() {
        map.insert(MODULE_KEY.to_owned(), Value::Null);
    }
}

/// The encoding of an entry a provider outside the host wrote (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md,
/// §3.14.1), `textless` its form without texts: described as written when the
/// build holds texts, without them otherwise, as any command of the host; of no module.
#[cfg(feature = "federation")]
pub(crate) fn encode_federated(entry: &Value, textless: &Value, texts: bool) -> Encoded {
    encode(if texts { entry } else { textless }, textless, true)
}

/// Builds the catalogue of `entries`, in their order (the order of names).
pub(crate) fn build(entries: &[CatalogEntry<'_>], modules: &[&str]) -> Catalog {
    let texts = texts_present();
    let encoded: Vec<Encoded> = entries
        .iter()
        .map(|entry| {
            let full = describe(entry, texts);
            // Without texts, the full description is already the form the fingerprint reads.
            if texts {
                encode(&full, &describe(entry, false), false)
            } else {
                encode(&full, &full, false)
            }
        })
        .collect();
    let empty = Pieces::default();
    let (full, index, fingerprint) = write_catalog(&empty, &encoded, modules, texts);
    // Each command's bytes moved into the catalogue, never copied.
    let mut describe = Vec::with_capacity(encoded.len());
    #[cfg(feature = "federation")]
    let mut index_entries = Vec::with_capacity(encoded.len());
    #[cfg(feature = "federation")]
    let mut textless = Vec::with_capacity(encoded.len());
    for command in encoded {
        describe.push(command.describe);
        #[cfg(feature = "federation")]
        {
            index_entries.push(command.index);
            textless.push(command.textless);
        }
    }
    Catalog {
        index,
        full,
        describe,
        fingerprint,
        texts,
        #[cfg(feature = "federation")]
        index_entries,
        #[cfg(feature = "federation")]
        textless,
    }
}

/// The catalogue of today: the commands of the frozen catalogue `frozen`, encoded once at the
/// freeze and never again, then `federated`, the commands the providers inscribed, in the order
/// of their names, each encoded once at its inscription (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1). It holds no description: a command of the host is described by the frozen
/// catalogue, a command inscribed by its own encoding.
#[cfg(feature = "federation")]
pub(crate) fn with_federated(
    frozen: &Catalog,
    modules: &[&str],
    federated: &[&Encoded],
) -> Catalog {
    let host = Pieces {
        describe: &frozen.describe,
        index: &frozen.index_entries,
        textless: &frozen.textless,
    };
    let (full, index, fingerprint) = write_catalog(&host, federated, modules, frozen.texts);
    Catalog {
        index,
        full,
        describe: Vec::new(),
        fingerprint,
        texts: frozen.texts,
        index_entries: Vec::new(),
        textless: Vec::new(),
    }
}

/// Commands encoded already, as three lists of bytes in one order: what a catalogue of today
/// takes of the frozen one.
#[derive(Default)]
struct Pieces<'a> {
    describe: &'a [Vec<u8>],
    index: &'a [Vec<u8>],
    textless: &'a [Vec<u8>],
}

/// Writes the whole catalogue, its compact index and its fingerprint from the commands of
/// `first`, then those of `then`, in their order: the bytes of each command put end to end as
/// they were encoded, the head written around them, each key named once. The text is the one
/// the writer of `serde_json` gives a map of these keys in this order; the fingerprint hashes,
/// in pieces, the form `{format, api_level, modules, commands}` of the forms without texts.
fn write_catalog<C: Borrow<Encoded>>(
    first: &Pieces<'_>,
    then: &[C],
    modules: &[&str],
    texts: bool,
) -> (Vec<u8>, Vec<u8>, ContentHash) {
    let then = || then.iter().map(Borrow::borrow);
    let describes = first
        .describe
        .iter()
        .map(Vec::as_slice)
        .chain(then().map(|command| command.describe.as_slice()));
    let entries = first
        .index
        .iter()
        .map(Vec::as_slice)
        .chain(then().map(|command| command.index.as_slice()));
    let forms = first
        .textless
        .iter()
        .map(Vec::as_slice)
        .chain(then().map(|command| command.textless.as_slice()));
    let format = serde_json::to_vec(CATALOG_FORMAT).unwrap_or_default();
    let level = serde_json::to_vec(&API_LEVEL).unwrap_or_default();
    let modules = serde_json::to_vec(modules).unwrap_or_default();
    let texts_word =
        serde_json::to_vec(if texts { TEXTS_PRESENT } else { TEXTS_ABSENT }).unwrap_or_default();
    let mut hashed = HashedBytes(ContentHasher::new());
    hashed.write_head(&[
        (FORMAT_KEY, &format[..]),
        (API_LEVEL_KEY, &level[..]),
        (MODULES_KEY, &modules[..]),
    ]);
    hashed.write_list(forms);
    let fingerprint = hashed.0.finish();
    let fingerprint_text = serde_json::to_vec(&fingerprint.to_string()).unwrap_or_default();
    // Sized once: the commands, a comma each, and the head around them (its values, and each
    // key with its quotes, colon and comma), so that a catalogue of megabytes is never copied
    // as it grows.
    let head = [
        FORMAT_KEY,
        API_LEVEL_KEY,
        FINGERPRINT_KEY,
        TEXTS_KEY,
        MODULES_KEY,
        Catalog::COMMANDS_KEY,
    ]
    .iter()
    .map(|key| key.len() + b"\"\":,".len())
    .sum::<usize>()
        + format.len()
        + level.len()
        + fingerprint_text.len()
        + texts_word.len()
        + modules.len()
        + b"{[]}".len();
    let sized = |pieces: &[Vec<u8>], encoded: fn(&Encoded) -> &[u8]| {
        let commands: usize = pieces.iter().map(Vec::len).sum::<usize>()
            + then().map(|command| encoded(command).len()).sum::<usize>();
        commands + pieces.len() + then().len() + head
    };
    let mut full = WrittenBytes(Vec::with_capacity(sized(first.describe, |command| {
        command.describe.as_slice()
    })));
    full.write_head(&[
        (FORMAT_KEY, &format[..]),
        (API_LEVEL_KEY, &level[..]),
        (FINGERPRINT_KEY, &fingerprint_text[..]),
        (TEXTS_KEY, &texts_word[..]),
        (MODULES_KEY, &modules[..]),
    ]);
    full.write_list(describes);
    let mut index = WrittenBytes(Vec::with_capacity(sized(first.index, |command| {
        command.index.as_slice()
    })));
    index.write_head(&[
        (FORMAT_KEY, &format[..]),
        (API_LEVEL_KEY, &level[..]),
        (FINGERPRINT_KEY, &fingerprint_text[..]),
        (TEXTS_KEY, &texts_word[..]),
    ]);
    index.write_list(entries);
    (full.0, index.0, fingerprint)
}

/// Where a catalogue is written in pieces: bytes put end to end.
trait CatalogSink {
    /// Puts `bytes` next.
    fn put(&mut self, bytes: &[u8]);

    /// Writes `{"key":value,…,` for each member of `members`, in their order.
    ///
    /// The keys are names of this module, plain words that JSON writes between quotes as they
    /// are (`write_key`).
    fn write_head(&mut self, members: &[(&str, &[u8])]) {
        self.put(b"{");
        for (key, value) in members {
            self.write_key(key);
            self.put(value);
            self.put(b",");
        }
    }

    /// Writes `"key":`, `key` a plain word of this module, never escaped.
    fn write_key(&mut self, key: &str) {
        self.put(b"\"");
        self.put(key.as_bytes());
        self.put(b"\":");
    }

    /// Writes `"commands":[…]}`, the commands `items` put end to end.
    fn write_list<'a>(&mut self, items: impl Iterator<Item = &'a [u8]>) {
        self.write_key(Catalog::COMMANDS_KEY);
        self.put(b"[");
        for (rank, item) in items.enumerate() {
            if rank > 0 {
                self.put(b",");
            }
            self.put(item);
        }
        self.put(b"]}");
    }
}

/// A catalogue written into bytes.
struct WrittenBytes(Vec<u8>);

impl CatalogSink for WrittenBytes {
    fn put(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }
}

/// A catalogue hashed as it is written, never held.
struct HashedBytes(ContentHasher);

impl CatalogSink for HashedBytes {
    fn put(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }
}

/// The catalogue a registry gives its readers (`Registry::catalog`): the frozen catalogue, or,
/// under the option `federation`, the catalogue of today, held while it is read, when a provider
/// has commands inscribed. It reads as a `&Catalog`.
pub struct CatalogRef<'a>(CatalogHeld<'a>);

/// What a [`CatalogRef`] holds.
enum CatalogHeld<'a> {
    /// The frozen catalogue of the registry.
    Frozen(&'a Catalog),
    /// The catalogue of today, merged with the commands of the providers.
    #[cfg(feature = "federation")]
    Today(std::sync::Arc<crate::federation::Today>),
}

impl<'a> CatalogRef<'a> {
    /// The frozen catalogue.
    pub(crate) fn frozen(catalog: &'a Catalog) -> Self {
        Self(CatalogHeld::Frozen(catalog))
    }

    /// The catalogue of today.
    #[cfg(feature = "federation")]
    pub(crate) fn today(today: std::sync::Arc<crate::federation::Today>) -> Self {
        Self(CatalogHeld::Today(today))
    }
}

impl core::ops::Deref for CatalogRef<'_> {
    type Target = Catalog;

    fn deref(&self) -> &Catalog {
        match &self.0 {
            CatalogHeld::Frozen(catalog) => catalog,
            #[cfg(feature = "federation")]
            CatalogHeld::Today(today) => &today.catalog,
        }
    }
}

/// The description of one command (`Registry::describe`): bytes made once, of the frozen
/// catalogue or, under the option `federation`, of the catalogue of today, held while they are
/// read. It reads as a `&[u8]`.
pub struct CatalogBytes<'a>(BytesHeld<'a>);

/// What a [`CatalogBytes`] holds.
enum BytesHeld<'a> {
    /// Bytes of the frozen catalogue.
    Frozen(&'a [u8]),
    /// The description of rank `.1` in the catalogue of today.
    #[cfg(feature = "federation")]
    Today(std::sync::Arc<crate::federation::Today>, usize),
}

impl<'a> CatalogBytes<'a> {
    /// Bytes of the frozen catalogue.
    pub(crate) fn frozen(bytes: &'a [u8]) -> Self {
        Self(BytesHeld::Frozen(bytes))
    }

    /// The description of rank `rank` in the catalogue of today.
    #[cfg(feature = "federation")]
    pub(crate) fn today(today: std::sync::Arc<crate::federation::Today>, rank: usize) -> Self {
        Self(BytesHeld::Today(today, rank))
    }
}

impl core::ops::Deref for CatalogBytes<'_> {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match &self.0 {
            BytesHeld::Frozen(bytes) => bytes,
            #[cfg(feature = "federation")]
            BytesHeld::Today(today, rank) => today.description(*rank),
        }
    }
}

impl core::fmt::Debug for CatalogBytes<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("CatalogBytes").field(&self.len()).finish()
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
            "title": format!("{} commands", crate::grammar::TOOL_NAME),
            "version": catalog[FINGERPRINT_KEY].as_str().unwrap_or_default(),
        },
        "servers": [{"url": "http://127.0.0.1"}],
        "security": [{"bearer": []}],
        "components": {"securitySchemes": {"bearer": {"type": "http", "scheme": "bearer"}}},
        "paths": paths,
    });
    serde_json::to_vec(&document)
}
