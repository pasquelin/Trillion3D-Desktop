//! The manual UTCP 1.1 of a catalogue (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.3), written by a pure
//! function: the same catalogue and the same endpoints give the same bytes.
//!
//! One tool per command, named as the command, in the order of the catalogue. Its `inputs`
//! hold the arguments of the command under one field, `args`, its `outputs` the envelope
//! `t3dd.result.v1` around the result schema; both are the schemas of the catalogue, moved,
//! only their `$schema` dropped where they nest, so the manual says what the gate reads. Its
//! tags are its domain, its class of effect and its module (`core` for a command of the
//! foundation or of the tool, as in OpenAPI), each once; a deprecated command says what
//! replaces it. Its template is the first the endpoints offer
//! for it: `sse` for the command that streams, then `http`, then `cli`. Every template names,
//! in `allowed_communication_protocols` (UTCP 1.1), exactly the protocols the manual uses.
//!
//! What the reference client does with arguments shapes two inputs. Its `cli` protocol
//! passes each argument to the shell as the text of the value (a map becomes the text of a
//! Python map, not JSON), and `--args` reads strict JSON only: under `cli`, `args` is
//! therefore a string holding JSON, its schema given by `contentSchema`; a tool under `cli`
//! has no `dry_run`: a dry run of it goes through the tool `command.call` (`dry_run: true`),
//! as its `args` says. Its `http` protocol
//! sends every argument not in the body as a query parameter, which refuses a boolean: under
//! `http`, `dry_run` is the text `true` or `false`, as the query of the route reads it. Its
//! `sse` protocol sends the body as JSON only when a header of the template says so: the
//! template `sse` carries `Content-Type: application/json`.
//!
//! The `cli` template is written for the system of the client (`UtcpEndpoints::system`).
//! Under Unix, bash passes the arguments as one argument of `--args`. Under Windows, Windows
//! PowerShell does not keep the quotes inside an argument of a native program: the arguments
//! go through the standard input (`--args -`), in UTF-8, in one called block `& { … }`, since
//! the client captures one statement per line; the program is called between apostrophes
//! (`& '<program>'`), so that a name that reads as a number stays a name. The template leaves
//! the code page of the console as it is: `t3dd call` answers in JSON all in ASCII (each
//! character past it written `\uXXXX`), which reads the same under any code page. `t3dd
//! call` writes its answer, success or failure, on its standard output only: the client
//! stops the call on the first line of the error output, and the envelope would be lost.
//! The client passes on to the program only the variables of the environment the template
//! names (`inherit_env_vars`): its own default list, and where the tool finds its hosts.

use serde_json::{Map, Value, json};
use t3dd_base::MessageTemplate;
use t3dd_command::{
    CATALOG_FORMAT, COMMANDS_ROUTE, CORE_MODULE_LABEL, CatalogCommand, CatalogSchema, CommandError,
    DRY_RUN_PARAMETER, JSON_MEDIA_TYPE, SCHEMA_DIALECT, codes, envelope_schema, grammar,
    nested_schema, take_catalog_commands,
};

use crate::endpoints::{ClientSystem, HttpEndpoint, Template, TemplateSet, UtcpEndpoints};
use crate::refusal::refusal;

/// The version of UTCP the manual declares: 1.1, the last published version of the
/// specification (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/013-commandes-reglages.md §9.4, constants).
pub const UTCP_VERSION: &str = "1.1.0";

/// The variable a client reads the session token from, sent as `Authorization: Bearer
/// <token>` to the HTTP server of the tool. A client namespaces it by the name it gives the
/// manual (a manual named `t3dd` reads `t3dd_T3DD_TOKEN`).
pub const TOKEN_VARIABLE: &str = "T3DD_TOKEN";

/// The command whose answer is a stream: the one the `sse` template serves.
pub const STREAMED_COMMAND: &str = t3dd_command::EVENT_READ;

/// The name of every call template: a provider name of UTCP takes letters, digits and
/// underscores only; written so that the manual is the same bytes each time.
const PROVIDER_NAME: &str = t3dd_command::grammar::TOOL_NAME;

/// The field of the inputs that holds the arguments of the command: the body of the `http`
/// and `sse` templates, the placeholder of the `cli` template.
pub(crate) const ARGS_FIELD: &str = "args";

/// The placeholder of [`ARGS_FIELD`] in the command of the `cli` template, as UTCP spells it.
pub(crate) const ARGS_PLACEHOLDER: &str = "UTCP_ARG_args_UTCP_END";

/// The value of `--args` that tells `t3dd call` to read the arguments on its standard input.
const STANDARD_INPUT: &str = "-";

/// What the `cli` template of a Windows client runs before piping the arguments, inside its
/// block: Windows PowerShell writes to the input of a native program in the encoding
/// `$OutputEncoding`, a preference read in the scope of the block; this makes it UTF-8,
/// without a byte-order mark. The output is left alone: `[Console]::OutputEncoding` would
/// change the code page of the whole window, past the call, and the answer of `t3dd call` is
/// all in ASCII.
const WINDOWS_UTF8_INPUT: &str = "$OutputEncoding = New-Object System.Text.UTF8Encoding $false";

/// What the field `args` of a tool under `cli` says: the text it holds, and how to ask for
/// a dry run, which the template has no field for.
const CLI_ARGS_DESCRIPTION: &str = "The arguments of the command, as the text of a JSON object. \
For a dry run, call the tool command.call with dry_run: true.";

/// Fixed (structure): the most tags a tool carries: its domain, its class of effect, its module.
const TAGS_PER_TOOL: usize = 3;

/// The scheme of the session token in the header `Authorization`, as the OpenAPI form of the
/// catalogue declares it (`bearer`).
const AUTH_SCHEME: &str = "Bearer";

/// A manual, as bytes of JSON: what `utcp.get_manual` answers, `utcp.export_manual` writes and
/// `GET /utcp` serves.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UtcpManual {
    bytes: Vec<u8>,
    tools: usize,
    protocols: TemplateSet,
}

impl UtcpManual {
    /// The bytes of the manual.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The bytes of the manual, given up.
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// The number of tools: one per command of the catalogue.
    pub const fn tool_count(&self) -> usize {
        self.tools
    }

    /// The templates the tools use, named by `allowed_communication_protocols`.
    pub const fn protocols(&self) -> TemplateSet {
        self.protocols
    }
}

/// The refusal of bytes that are not a full catalogue.
static CATALOG_UNREADABLE: MessageTemplate = MessageTemplate::checked(
    "the bytes given are not a full catalogue t3dd.catalog.v1: {reason}",
    &["reason"],
    Some("give the full form of the catalogue"),
    Some("command.get_catalog"),
);

/// The refusal of a catalogue that names a command off the grammar of names.
static NAME_OFF_GRAMMAR: MessageTemplate = MessageTemplate::checked(
    "the catalogue names a command off the grammar of names: {name}",
    &["name"],
    None,
    None,
);

/// The refusal of a command only a template over HTTP could call, with HTTP off.
static HTTP_OFF: MessageTemplate = MessageTemplate::checked(
    "the HTTP server of the tool is off: no template asked for can call {name}",
    &["name"],
    Some("turn the HTTP server of the tool on, or ask for the cli template too"),
    Some(t3dd_command::grammar::cited_below::HTTP_ENABLE),
);

/// The refusal of a command the templates asked for do not cover.
static TEMPLATES_MISS: MessageTemplate = MessageTemplate::checked(
    "the templates asked for do not cover {name}",
    &["name"],
    Some(
        "ask for the cli template, which covers every command, in the setting utcp.templates \
         or the argument templates",
    ),
    None,
);

/// The refusal of a catalogue whose command lacks a field.
static FIELD_MISSING: MessageTemplate = MessageTemplate::checked(
    "a command of the catalogue lacks a field: {field}",
    &["field"],
    Some("give the full form of the catalogue"),
    Some("command.get_catalog"),
);

/// How one tool is called: its template, with the HTTP server it reaches.
#[derive(Clone, Copy)]
enum Call {
    /// The `cli` template.
    Cli,
    /// The `http` template, on this server.
    Http(HttpEndpoint),
    /// The `sse` template, on this server.
    Sse(HttpEndpoint),
}

/// Why no template asked for can call a command.
#[derive(Clone, Copy)]
enum Uncovered {
    /// A template over HTTP asked for would call it, with HTTP on.
    HttpOff,
    /// No template asked for would call it, HTTP on or not.
    NotAsked,
}

impl Call {
    /// The template.
    const fn template(self) -> Template {
        match self {
            Self::Cli => Template::Cli,
            Self::Http(_) => Template::Http,
            Self::Sse(_) => Template::Sse,
        }
    }
}

/// The manual UTCP 1.1 of `catalog_full`, the bytes of the full form of a catalogue
/// (`t3dd.catalog.v1`, `Catalog::full`), with the templates of `endpoints`. A pure function.
///
/// Refused, with `command.invalid_arguments`, when the bytes are not a full catalogue or name
/// a command off the grammar (a name enters the command of the `cli` template); with
/// `command.unavailable`, when no template asked for can call a command: its hint is to ask
/// for another template (`utcp.templates`) when HTTP on would not mend it, else to turn HTTP
/// on (`http.enable`).
pub fn utcp_manual(
    catalog_full: &[u8],
    endpoints: &UtcpEndpoints,
) -> Result<UtcpManual, CommandError> {
    let mut catalog: Value =
        serde_json::from_slice(catalog_full).map_err(|error| unreadable(error.to_string()))?;
    if catalog["format"] != CATALOG_FORMAT {
        return Err(unreadable(format!("its format is not {CATALOG_FORMAT}")));
    }
    let api_level = catalog["api_level"]
        .as_u64()
        .ok_or_else(|| unreadable("it gives no level of API".to_owned()))?;
    let commands = take_catalog_commands(&mut catalog)
        .ok_or_else(|| unreadable("it holds no list of commands".to_owned()))?;
    // The calls first, so that each template names the protocols of the whole manual.
    let mut calls = Vec::with_capacity(commands.len());
    let mut used = TemplateSet::NONE;
    let (mut not_asked, mut http_off) = (None, None);
    for command in &commands {
        let name = named(CatalogCommand::name_of(command))?;
        if grammar::check_command_name(name).is_err() {
            return Err(refusal(
                codes::INVALID_ARGUMENTS,
                &NAME_OFF_GRAMMAR,
                "name",
                name.to_owned(),
            ));
        }
        match call_for(name, endpoints) {
            Ok(call) => {
                used = used.with(call.template());
                calls.push(call);
            }
            Err(Uncovered::NotAsked) => {
                not_asked.get_or_insert(name);
            }
            Err(Uncovered::HttpOff) => {
                http_off.get_or_insert(name);
            }
        }
    }
    if let Some(refused) = uncovered_refusal(not_asked, http_off) {
        return Err(refused);
    }
    let protocols = Value::from(used.members().map(Template::as_str).collect::<Vec<_>>());
    let tools = commands
        .into_iter()
        .zip(calls)
        .map(|(command, call)| tool(command, call, endpoints, &protocols))
        .collect::<Result<Vec<_>, _>>()?;
    let count = tools.len();
    let manual = json!({
        "utcp_version": UTCP_VERSION,
        "manual_version": format!("{api_level}.0.0"),
        "tools": tools,
    });
    Ok(UtcpManual {
        bytes: manual.to_string().into_bytes(),
        tools: count,
        protocols: used,
    })
}

/// The refusal of bytes that are not a full catalogue, for `reason`.
fn unreadable(reason: String) -> CommandError {
    refusal(
        codes::INVALID_ARGUMENTS,
        &CATALOG_UNREADABLE,
        "reason",
        reason,
    )
}

/// The refusal of a command of the catalogue that lacks `field`.
fn missing(field: &'static str) -> CommandError {
    refusal(
        codes::INVALID_ARGUMENTS,
        &FIELD_MISSING,
        "field",
        field.to_owned(),
    )
}

/// The name of a command of the catalogue.
fn named(name: Option<&str>) -> Result<&str, CommandError> {
    name.ok_or_else(|| missing("name"))
}

/// How the command `name` is called: the first template the endpoints offer for it, in the
/// order `sse` (for the command that streams), `http`, `cli`.
fn call_for(name: &str, endpoints: &UtcpEndpoints) -> Result<Call, Uncovered> {
    let asked = endpoints.templates();
    match endpoints.http() {
        Some(http) if name == STREAMED_COMMAND && asked.contains(Template::Sse) => {
            Ok(Call::Sse(http))
        }
        Some(http) if asked.contains(Template::Http) => Ok(Call::Http(http)),
        _ if asked.contains(Template::Cli) => Ok(Call::Cli),
        _ => {
            // A template over HTTP asked for that would call it reaches here only with HTTP
            // off: with HTTP on, the arms above take it.
            let over_http = asked.contains(Template::Http)
                || (name == STREAMED_COMMAND && asked.contains(Template::Sse));
            Err(if over_http {
                Uncovered::HttpOff
            } else {
                Uncovered::NotAsked
            })
        }
    }
}

/// The refusal of a manual some commands of which no template can call: that the templates
/// asked for miss a command first, since turning HTTP on would not mend it; else that HTTP is
/// off. Each names the first command it concerns.
fn uncovered_refusal(not_asked: Option<&str>, http_off: Option<&str>) -> Option<CommandError> {
    let (message, name) = match (not_asked, http_off) {
        (Some(name), _) => (&TEMPLATES_MISS, name),
        (None, Some(name)) => (&HTTP_OFF, name),
        (None, None) => return None,
    };
    Some(refusal(
        codes::UNAVAILABLE,
        message,
        "name",
        name.to_owned(),
    ))
}

/// The tool of one command of the catalogue, its schemas moved out of it.
fn tool(
    mut command: Value,
    call: Call,
    endpoints: &UtcpEndpoints,
    protocols: &Value,
) -> Result<Value, CommandError> {
    let input = nested_schema(take_schema(&mut command, CatalogSchema::Input)?);
    // Nested by `envelope_schema`.
    let result = take_schema(&mut command, CatalogSchema::Result)?;
    let entry = CatalogCommand::read(&command);
    let name = named(entry.name)?;
    let effect = entry.effect.ok_or_else(|| missing("effect"))?;
    let undo = entry.undo.ok_or_else(|| missing("undo"))?;
    let module = entry.module.unwrap_or(CORE_MODULE_LABEL);
    // Each tag once: a domain may share its name with a class of effect or a module.
    let mut tags = Vec::with_capacity(TAGS_PER_TOOL);
    for tag in [grammar::domain_of(name), effect, module] {
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    Ok(json!({
        "name": name,
        "description": description(&entry, effect, undo),
        "inputs": inputs(call.template(), input),
        "outputs": envelope_schema(result),
        "tags": tags,
        "tool_call_template": call_template(call, name, endpoints, protocols),
    }))
}

/// The schema `schema` of `command`, moved out of it.
fn take_schema(command: &mut Value, schema: CatalogSchema) -> Result<Value, CommandError> {
    match schema.take(command) {
        Some(taken @ Value::Object(_)) => Ok(taken),
        _ => Err(missing(schema.key())),
    }
}

/// What the tool does, for a reader: the summary, the details, whether it is deprecated and
/// by what it is replaced, the class of effect and the undo of the command. A catalogue
/// without texts gives the rest without the summary and the details.
fn description(command: &CatalogCommand<'_>, effect: &str, undo: &str) -> String {
    let mut text = String::new();
    command.write_description_head(&mut text);
    text.push_str("Effect: ");
    text.push_str(effect);
    text.push_str("; undo: ");
    text.push_str(undo);
    text.push('.');
    text
}

/// The inputs of the tool under `template`, around the schema of the arguments.
fn inputs(template: Template, args: Value) -> Value {
    let mut properties = Map::new();
    match template {
        Template::Cli => {
            properties.insert(
                ARGS_FIELD.to_owned(),
                json!({
                    "type": "string",
                    "description": CLI_ARGS_DESCRIPTION,
                    "contentMediaType": JSON_MEDIA_TYPE,
                    "contentSchema": args,
                }),
            );
        }
        Template::Http => {
            properties.insert(ARGS_FIELD.to_owned(), args);
            properties.insert(
                DRY_RUN_PARAMETER.to_owned(),
                json!({
                    "type": "string",
                    "enum": ["true", "false"],
                    "description": "\"true\": describe what the command would change, and change nothing.",
                }),
            );
        }
        Template::Sse => {
            properties.insert(ARGS_FIELD.to_owned(), args);
        }
    }
    json!({
        "$schema": SCHEMA_DIALECT,
        "type": "object",
        "properties": properties,
        "required": [ARGS_FIELD],
        "additionalProperties": false,
    })
}

/// The call template of the command `name`.
fn call_template(call: Call, name: &str, endpoints: &UtcpEndpoints, protocols: &Value) -> Value {
    let mut template = Map::new();
    template.insert("name".to_owned(), Value::from(PROVIDER_NAME));
    template.insert(
        "call_template_type".to_owned(),
        Value::from(call.template().as_str()),
    );
    template.insert(
        "allowed_communication_protocols".to_owned(),
        protocols.clone(),
    );
    match call {
        Call::Cli => {
            let program = endpoints.program();
            let command = match endpoints.system() {
                ClientSystem::Unix => {
                    format!("{program} call {name} --{ARGS_FIELD} {ARGS_PLACEHOLDER}")
                }
                // One expression, a called block: the reference client captures the output
                // of one statement per line (`$CMD_0_OUTPUT = <command> 2>&1 | Out-String`).
                // The program is called by `&` between apostrophes, so that no name of it
                // reads as a value (`0x10`, `007`): `plain_program` refuses an apostrophe,
                // nothing closes it early.
                ClientSystem::Windows => format!(
                    "& {{ {WINDOWS_UTF8_INPUT}; {ARGS_PLACEHOLDER} | & '{program}' call {name} \
                     --{ARGS_FIELD} {STANDARD_INPUT} }}"
                ),
            };
            template.insert("commands".to_owned(), json!([{ "command": command }]));
            template.insert(
                "inherit_env_vars".to_owned(),
                Value::from(endpoints.inherited_variables()),
            );
        }
        Call::Http(http) | Call::Sse(http) => {
            let url = format!("http://{}{COMMANDS_ROUTE}{name}", http.address());
            template.insert("url".to_owned(), Value::from(url));
            if let Call::Http(_) = call {
                template.insert("http_method".to_owned(), Value::from("POST"));
                template.insert("content_type".to_owned(), Value::from(JSON_MEDIA_TYPE));
            } else {
                // The template `sse` has no `content_type`: the reference client sends the
                // body as JSON only when a header of the template says so.
                template.insert(
                    "headers".to_owned(),
                    json!({ "Content-Type": JSON_MEDIA_TYPE }),
                );
            }
            template.insert("body_field".to_owned(), Value::from(ARGS_FIELD));
            template.insert(
                "auth".to_owned(),
                json!({
                    "auth_type": "api_key",
                    "api_key": format!("{AUTH_SCHEME} ${{{TOKEN_VARIABLE}}}"),
                    "var_name": "Authorization",
                    "location": "header",
                }),
            );
        }
    }
    Value::Object(template)
}
