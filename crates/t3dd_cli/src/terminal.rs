//! The terminal (docs/design/commandes.md §3.12.1): a tree of subcommands built at run time from
//! the catalogue with the building interface of `clap` — no second definition of the arguments:
//! a field of a command is an option `--field`, a composed field is given as JSON, or the whole
//! by `--args` —; the answer as the envelope in JSON, or for a person; a stable exit status.
//!
//! `clap` without its option `string` names its commands and options by texts that live as long
//! as the process: the catalogue the tree is built from is given as such ([`leak_catalog`], one
//! per run of the terminal).

use clap::{Arg, ArgAction, ArgMatches, Command};
use serde_json::{Map, Value};
use t3dd_base::MessageTemplate;
use t3dd_command::grammar::NAME_MIN_SEGMENTS;
use t3dd_command::{
    CALL_BY_NAME, CatalogCommand, CatalogSchema, CommandError, Status, WrittenEnvelope, codes,
};

use crate::codes::{HOST_AMBIGUOUS, HOST_NONE, HOST_UNREACHABLE};
use t3dd_utcp::refusal_of;

/// Fixed (format): the key of the commands of a catalogue `t3dd.catalog.v1`.
pub(crate) const COMMANDS_KEY: &str = "commands";

/// Fixed (format): the key of the fields of a schema.
const PROPERTIES_KEY: &str = "properties";
/// Fixed (format): the key of the type of a schema.
const TYPE_KEY: &str = "type";
/// Fixed (format): the key of the description of a schema.
const DESCRIPTION_KEY: &str = "description";
/// Fixed (format): the type of a schema whose value is a text, taken as it is written.
const STRING_TYPE: &str = "string";
/// Fixed (format): the key of the status a result of a lot or a script carries.
const RESULT_STATUS_KEY: &str = "status";
/// Fixed (format): the status of a lot that went on past a failed step.
const PARTIAL_STATUS: &str = "partial";

/// Fixed (structure): the option that gives the whole arguments, as a JSON object
/// (`t3dd_command::grammar::ARGS_OPTION` without its dashes).
pub(crate) const ARGS: &str = "args";
/// Fixed (structure): the option that asks a dry run.
pub(crate) const DRY_RUN: &str = "dry-run";
/// Fixed (structure): the option that writes the envelope as JSON.
pub(crate) const JSON: &str = "json";
/// Fixed (structure): the option that names the host to attach to.
pub(crate) const ATTACH: &str = "attach";
/// Fixed (structure): the subcommand that calls a command by its name.
pub(crate) const CALL: &str = "call";
/// Fixed (format): the field of `command.call` that names the command, and of its dry run.
const NAME: &str = "name";
/// Fixed (format): the field of `command.call` that asks a dry run.
const DRY_RUN_FIELD: &str = "dry_run";

/// Fixed (structure): the identifiers of the tool's own options and arguments in the tree of
/// `clap`. A field of a schema is an option whose identifier is its name, an identifier of the
/// grammar (no `:`): none of these is ever one, so that a field named `name`, `args`, `attach` or
/// `file` is read from its own option, never from the tool's (A1).
pub(crate) const ARGS_ID: &str = "t3dd:args";
/// See [`ARGS_ID`].
pub(crate) const DRY_RUN_ID: &str = "t3dd:dry-run";
/// See [`ARGS_ID`].
pub(crate) const JSON_ID: &str = "t3dd:json";
/// See [`ARGS_ID`].
pub(crate) const ATTACH_ID: &str = "t3dd:attach";
/// See [`ARGS_ID`].
const NAME_ID: &str = "t3dd:name";
/// See [`ARGS_ID`].
const FILE_ID: &str = "t3dd:file";
/// See [`ARGS_ID`].
const TOPICS_ID: &str = "t3dd:topics";
/// See [`ARGS_ID`].
const AFTER_ID: &str = "t3dd:after";

/// Fixed (structure): the exit status of `done` or `unchanged` (§3.12.1).
pub(crate) const STATUS_DONE: u8 = 0;
/// Fixed (structure): the exit status of a command that failed.
pub(crate) const STATUS_FAILED: u8 = 1;
/// Fixed (structure): the exit status of a command line not understood.
pub(crate) const STATUS_USAGE: u8 = 2;
/// Fixed (structure): the exit status of a call refused.
pub(crate) const STATUS_REFUSED: u8 = 3;
/// Fixed (structure): the exit status of the link: no host, a link broken, no answer in time.
pub(crate) const STATUS_LINK: u8 = 4;
/// Fixed (structure): the exit status of a lot that went on past a failed step.
pub(crate) const STATUS_PARTIAL: u8 = 5;

/// Fixed (structure): the words of the terminal that follow the events of topics, and the command
/// they call again (§3.12.1: `t3dd events follow --topics …`, `event.read` called again with
/// `after`).
pub(crate) const FOLLOW: (&str, &str, &str) = ("events", "follow", "event.read");
/// Fixed (structure): the option of `events follow` that names the topics.
const TOPICS: &str = "topics";
/// Fixed (structure): the option of `events follow` that says where to start.
const AFTER: &str = "after";
/// Fixed (structure): the commands whose one text field the terminal fills from a file given as
/// its positional argument (`t3dd script run <file>`), and that field.
pub(crate) const FILE_FIELDS: &[(&str, &str)] = &[("script.run", "script")];

/// A shortcut of the terminal to a command of the catalogue (§3.12.1, the table of the terminal):
/// its words, the command, and the field its one positional argument fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shortcut {
    /// The words of the terminal.
    pub words: &'static str,
    /// The command of the catalogue.
    pub command: &'static str,
    /// The field its positional argument fills, if it takes one.
    pub positional: Option<&'static str>,
}

/// Fixed (structure): the shortcuts of the terminal to commands of the catalogue (§3.12.1).
pub(crate) const SHORTCUTS: &[Shortcut] = &[
    Shortcut {
        words: "hosts",
        command: "host.list",
        positional: None,
    },
    Shortcut {
        words: "launch",
        command: "host.launch",
        positional: Some("program"),
    },
    Shortcut {
        words: "confirm",
        command: "confirmation.approve",
        positional: Some("token"),
    },
];

/// An entry point of the process: a subcommand that is no command of the catalogue, and why
/// (§3.12.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProcessEntryPoint {
    /// Its words.
    pub words: &'static str,
    /// Why it is not a command.
    pub why: &'static str,
}

/// Fixed (structure): the entry points of the process the terminal offers (§3.12.1), read by the
/// test of parity: each is no command of the catalogue, for its reason.
pub(crate) const PROCESS_ENTRY_POINTS: &[ProcessEntryPoint] = &[
    ProcessEntryPoint {
        words: "mcp",
        why: "it makes the standard input and output of the process itself the channel of MCP; a command is called through a channel that exists already",
    },
    ProcessEntryPoint {
        words: "--help",
        why: "the help is drawn from the catalogue; no action",
    },
    ProcessEntryPoint {
        words: "serve",
        why: "it keeps the tool alive as a server, without a terminal; a command answers and ends. --http only calls http.enable at the start",
    },
    ProcessEntryPoint {
        words: "--version",
        why: "the version of the tool; no action",
    },
];

/// The catalogue the tree is built from, kept for the life of the process.
pub fn leak_catalog(catalog: &[u8]) -> &'static Value {
    let value = serde_json::from_slice::<Value>(catalog).unwrap_or(Value::Null);
    Box::leak(Box::new(value))
}

/// The commands of a catalogue.
fn commands(catalog: &'static Value) -> impl Iterator<Item = &'static Value> {
    catalog[COMMANDS_KEY].as_array().into_iter().flatten()
}

/// The text `key` of `value`, or an empty text.
fn text(value: &'static Value, key: &str) -> &'static str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The name of `command`, an entry of the catalogue, or an empty text.
fn name_of(command: &'static Value) -> &'static str {
    CatalogCommand::name_of(command).unwrap_or_default()
}

/// The fields of the arguments of `command`, an entry of the catalogue.
fn fields_of(command: &Value) -> Option<&Map<String, Value>> {
    command[CatalogSchema::Input.key()][PROPERTIES_KEY].as_object()
}

/// The options of the global arguments every subcommand takes.
pub(crate) fn global_arguments(command: Command) -> Command {
    command
        .arg(
            Arg::new(JSON_ID)
                .long(JSON)
                .global(true)
                .action(ArgAction::SetTrue)
                .help("Write the envelope as JSON, whatever cli.output says"),
        )
        .arg(
            Arg::new(ATTACH_ID)
                .long(ATTACH)
                .global(true)
                .value_name("HOST")
                .help(
                    "The host to reach: the number of its process, or the file of its announcement",
                ),
        )
        .arg(
            Arg::new(crate::entry::LAUNCH_ID)
                .long(crate::entry::LAUNCH)
                .global(true)
                .value_name("PROGRAM")
                .conflicts_with(ATTACH_ID)
                .help(
                    "Launch this host as a child of the tool, its arguments after --, call it, and stop it at the end",
                ),
        )
        .args(crate::entry::HOST_FLAGS.iter().map(|flag| {
            // Read by the facade, never by the tool: taken as the system gives it.
            Arg::new(flag.id)
                .long(flag.name)
                .global(true)
                .value_name(flag.value)
                .value_parser(clap::value_parser!(std::ffi::OsString))
                .action(ArgAction::Append)
                .help(flag.help)
        }))
}

/// The options of a call: `--args`, `--dry-run`.
fn call_arguments(command: Command) -> Command {
    command
        .arg(
            Arg::new(ARGS_ID).long(ARGS).value_name("JSON").help(
                "The arguments, as a JSON object; a field given as an option replaces its value",
            ),
        )
        .arg(
            Arg::new(DRY_RUN_ID)
                .long(DRY_RUN)
                .action(ArgAction::SetTrue)
                .help("Say what the call would do, and do nothing"),
        )
}

/// Fixed (structure): the other words of the terminal for a command of the catalogue, under its
/// domain (§3.12.1): `t3dd http on`, `t3dd http off` and `t3dd utcp manual`.
pub(crate) const ALIASES: &[(&str, &str)] = &[
    ("http.enable", "on"),
    ("http.disable", "off"),
    ("utcp.get_manual", "manual"),
];

/// The leaf of `command`: an option per field of its arguments.
fn leaf(verb: &'static str, command: &'static Value) -> Command {
    let read = CatalogCommand::read(command);
    let mut leaf = call_arguments(Command::new(verb).about(read.summary.unwrap_or_default()));
    let name = read.name.unwrap_or_default();
    for (aliased, alias) in ALIASES {
        if *aliased == name {
            leaf = leaf.visible_alias(*alias);
        }
    }
    let fields = fields_of(command);
    if let Some((_, filled)) = FILE_FIELDS.iter().find(|(command, _)| *command == name) {
        leaf = leaf.arg(
            Arg::new(FILE_ID)
                .value_name("FILE")
                .help(format!("A file whose text fills the field {filled}")),
        );
    }
    for (field, schema) in fields.into_iter().flatten() {
        // A field named as an option of the tool is given by `--args`.
        if field == ARGS || global_word(field) {
            continue;
        }
        leaf = leaf.arg(
            Arg::new(field.as_str())
                .long(field.as_str())
                .value_name(text(schema, TYPE_KEY))
                .help(text(schema, DESCRIPTION_KEY)),
        );
    }
    leaf
}

/// Places `command`, named by `path`, under `node`.
fn place(node: Command, path: &[&'static str], command: &'static Value) -> Command {
    match path {
        [] => node,
        [verb] => node.subcommand(leaf(verb, command)),
        [head, rest @ ..] => {
            let mut node = node;
            let child = node
                .find_subcommand_mut(head)
                .map(|found| std::mem::replace(found, Command::new(*head)));
            let child = child.unwrap_or_else(|| Command::new(*head).subcommand_required(true));
            let placed = place(child, rest, command);
            match node.find_subcommand_mut(head) {
                Some(found) => {
                    *found = placed;
                    node
                }
                None => node.subcommand(placed),
            }
        }
    }
}

/// Whether `word` is the long name of an option every subcommand takes.
fn global_word(word: &str) -> bool {
    word == JSON
        || word == ATTACH
        || word == crate::entry::LAUNCH
        || crate::entry::HOST_FLAGS
            .iter()
            .any(|flag| flag.name == word)
}

/// Whether `word` is a word of the terminal itself: `call`, a shortcut, an entry point.
fn reserved_word(word: &str) -> bool {
    word == CALL
        || word == FOLLOW.0
        || SHORTCUTS.iter().any(|shortcut| shortcut.words == word)
        || PROCESS_ENTRY_POINTS.iter().any(|entry| entry.words == word)
}

/// The tree of the terminal of `catalog`: one subcommand per command of the catalogue, under its
/// domain, a field an option; `call` for a command by its name; the shortcuts; the entry points
/// of the process.
pub fn cli_tree(catalog: &'static Value) -> Command {
    let mut tree = global_arguments(
        Command::new("t3dd")
            .version(env!("CARGO_PKG_VERSION"))
            .about(
                "Drive the engine from a terminal: each subcommand is a command of the catalogue",
            )
            .subcommand_required(true),
    );
    tree = tree.subcommand(call_arguments(
        Command::new(CALL)
            .about("Call a command by its name")
            .arg(Arg::new(NAME_ID).required(true).value_name("COMMAND")),
    ));
    // A shortcut, or the follow of events, only to a command the catalogue holds: the tree
    // offers nothing that would answer an unknown command.
    for shortcut in SHORTCUTS
        .iter()
        .filter(|shortcut| command_named(catalog, shortcut.command).is_some())
    {
        let mut sub = call_arguments(Command::new(shortcut.words).about(shortcut.command));
        if let Some(field) = shortcut.positional {
            sub = sub.arg(Arg::new(field).required(true));
        }
        tree = tree.subcommand(sub);
    }
    tree = tree
        .subcommand(crate::entry::mcp_subcommand())
        .subcommand(crate::entry::serve_subcommand());
    if command_named(catalog, FOLLOW.2).is_some() {
        tree = tree.subcommand(
            Command::new(FOLLOW.0)
                .about(FOLLOW.2)
                .subcommand_required(true)
                .subcommand(
                    Command::new(FOLLOW.1)
                        .about("Write each event of the topics as one line of JSON, as they come")
                        .arg(
                            Arg::new(TOPICS_ID)
                                .long(TOPICS)
                                .required(true)
                                .value_delimiter(',')
                                .action(ArgAction::Append)
                                .help("The topics, separated by commas"),
                        )
                        .arg(
                            Arg::new(AFTER_ID)
                                .long(AFTER)
                                .value_parser(clap::value_parser!(u64))
                                .help("The number to read after"),
                        ),
                ),
        );
    }
    for command in commands(catalog) {
        let path: Vec<&'static str> = name_of(command).split('.').collect();
        // A domain named as a word of the terminal keeps its commands under `call`.
        let reserved = path.first().is_some_and(|domain| reserved_word(domain));
        if path.len() >= NAME_MIN_SEGMENTS && !reserved {
            tree = place(tree, &path, command);
        }
    }
    tree
}

/// A call the terminal asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TerminalCall {
    /// The command, or `command.call` for a dry run.
    pub name: String,
    /// Its arguments, as a JSON object.
    pub args: String,
}

/// The refusal of arguments that are not a JSON object.
static NOT_AN_OBJECT: MessageTemplate = MessageTemplate::checked(
    "--args is not a JSON object: {why}",
    &["why"],
    Some("give the arguments as one JSON object, its fields by their names"),
    Some("command.describe"),
);

/// The value of the option `field` of the schema `schema`: a text as it is written, anything else
/// read as JSON, or taken as a text when it is not JSON.
fn field_value(raw: &str, schema: Option<&Value>) -> Value {
    let kind = schema
        .and_then(|schema| schema.get(TYPE_KEY))
        .and_then(Value::as_str);
    if kind == Some(STRING_TYPE) {
        return Value::String(raw.to_owned());
    }
    serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_owned()))
}

/// The arguments of a leaf `matches` of `command`: `--args`, then each field given as an option.
fn arguments_of(
    matches: &ArgMatches,
    command: Option<&'static Value>,
) -> Result<Map<String, Value>, CommandError> {
    let mut args = match matches.get_one::<String>(ARGS_ID) {
        Some(given) => match serde_json::from_str::<Value>(given) {
            Ok(Value::Object(object)) => object,
            Ok(_) => {
                return Err(refusal_of(
                    codes::INVALID_ARGUMENTS,
                    &NOT_AN_OBJECT,
                    vec![("why", "another JSON value".to_owned())],
                ));
            }
            Err(error) => {
                return Err(refusal_of(
                    codes::INVALID_ARGUMENTS,
                    &NOT_AN_OBJECT,
                    vec![("why", error.to_string())],
                ));
            }
        },
        None => Map::new(),
    };
    let fields = command.and_then(fields_of);
    for (field, schema) in fields.into_iter().flatten() {
        if let Ok(Some(raw)) = matches.try_get_one::<String>(field) {
            args.insert(field.clone(), field_value(raw, Some(schema)));
        }
    }
    Ok(args)
}

/// The call `args` of `name`, made a dry run by `command.call` when asked.
fn made_call(name: &str, args: Map<String, Value>, dry_run: bool) -> TerminalCall {
    made_call_of(name, Value::Object(args), dry_run)
}

/// The call of `name` with the arguments `args`, a JSON text, made a dry run by `command.call`
/// when asked: the route of a command of the server of HTTP.
pub(crate) fn made_call_text(name: &str, args: String, dry_run: bool) -> TerminalCall {
    if !dry_run {
        return TerminalCall {
            name: name.to_owned(),
            args,
        };
    }
    // Arguments that are no JSON go as a text: the gate refuses them, naming the field.
    let args = serde_json::from_str(&args).unwrap_or(Value::String(args));
    made_call_of(name, args, true)
}

/// The call of `name` with `args`, made a dry run by `command.call` when asked.
fn made_call_of(name: &str, args: Value, dry_run: bool) -> TerminalCall {
    if dry_run {
        let mut wrapped = Map::new();
        wrapped.insert(NAME.to_owned(), Value::String(name.to_owned()));
        wrapped.insert(ARGS.to_owned(), args);
        wrapped.insert(DRY_RUN_FIELD.to_owned(), Value::Bool(true));
        return TerminalCall {
            name: CALL_BY_NAME.to_owned(),
            args: Value::Object(wrapped).to_string(),
        };
    }
    TerminalCall {
        name: name.to_owned(),
        args: args.to_string(),
    }
}

/// The command of `catalog` named `name`.
fn command_named(catalog: &'static Value, name: &str) -> Option<&'static Value> {
    commands(catalog).find(|command| name_of(command) == name)
}

/// The call the terminal asks by `matches`, read from the tree of `catalog`; `None` for an entry
/// point of the process.
///
/// # Errors
///
/// `--args` is not a JSON object.
pub(crate) fn call_of(
    matches: &ArgMatches,
    catalog: &'static Value,
) -> Result<Option<TerminalCall>, CommandError> {
    let Some((first, sub)) = matches.subcommand() else {
        return Ok(None);
    };
    if first == CALL {
        let name = sub.get_one::<String>(NAME_ID).cloned().unwrap_or_default();
        let args = arguments_of(sub, command_named(catalog, &name))?;
        return Ok(Some(made_call(&name, args, sub.get_flag(DRY_RUN_ID))));
    }
    if let Some(shortcut) = SHORTCUTS.iter().find(|shortcut| shortcut.words == first) {
        let mut args = arguments_of(sub, command_named(catalog, shortcut.command))?;
        if let Some(field) = shortcut.positional
            && let Some(value) = sub.get_one::<String>(field)
        {
            args.insert(field.to_owned(), Value::String(value.clone()));
        }
        return Ok(Some(made_call(
            shortcut.command,
            args,
            sub.get_flag(DRY_RUN_ID),
        )));
    }
    if first == FOLLOW.0
        || PROCESS_ENTRY_POINTS
            .iter()
            .any(|entry| entry.words == first)
    {
        return Ok(None);
    }
    let mut path = vec![first];
    let mut leaf = sub;
    while let Some((word, deeper)) = leaf.subcommand() {
        path.push(word);
        leaf = deeper;
    }
    let name = path.join(".");
    let mut args = arguments_of(leaf, command_named(catalog, &name))?;
    if let Some((_, field)) = FILE_FIELDS.iter().find(|(command, _)| *command == name)
        && let Ok(Some(file)) = leaf.try_get_one::<String>(FILE_ID)
    {
        let text = std::fs::read_to_string(file).map_err(|error| {
            refusal_of(
                codes::INVALID_ARGUMENTS,
                &UNREAD_FILE,
                vec![("file", file.clone()), ("why", error.to_string())],
            )
        })?;
        args.insert((*field).to_owned(), Value::String(text));
    }
    Ok(Some(made_call(&name, args, leaf.get_flag(DRY_RUN_ID))))
}

/// What `t3dd events follow` asks: its topics, and the number to read after.
pub(crate) fn follow_of(matches: &ArgMatches) -> Option<(Vec<String>, u64)> {
    let (first, sub) = matches.subcommand()?;
    if first != FOLLOW.0 {
        return None;
    }
    let (_, follow) = sub.subcommand()?;
    let topics = follow.get_many::<String>(TOPICS_ID)?.cloned().collect();
    let after = follow.get_one::<u64>(AFTER_ID).copied().unwrap_or_default();
    Some((topics, after))
}

/// The refusal of a file that cannot be read.
static UNREAD_FILE: MessageTemplate = MessageTemplate::checked(
    "the file {file} cannot be read: {why}",
    &["file", "why"],
    None,
    None,
);

/// The exit status of the terminal for an envelope (§3.12.1): 0 `done` or `unchanged`; 1 a
/// failure; 2 a command line not understood; 3 a refusal; 4 the link; 5 a lot that went on past
/// a failed step.
pub(crate) fn exit_status(envelope: &[u8]) -> u8 {
    status_of(WrittenEnvelope::read(envelope).as_ref())
}

/// The exit status of the terminal for an envelope already read, `None` when it is not one.
pub(crate) fn status_of(read: Option<&WrittenEnvelope>) -> u8 {
    let Some(read) = read else {
        return STATUS_FAILED;
    };
    match read.status() {
        Status::Done | Status::Unchanged => {
            if read.result_text(RESULT_STATUS_KEY) == Some(PARTIAL_STATUS) {
                STATUS_PARTIAL
            } else {
                STATUS_DONE
            }
        }
        Status::Pending => STATUS_DONE,
        Status::Failed => code_status(read.error_code().unwrap_or_default()),
    }
}

/// The exit status of a failure of `code`.
pub(crate) fn code_status(code: &str) -> u8 {
    let refused = [
        codes::PERMISSION_DENIED,
        codes::NEEDS_CONFIRMATION,
        codes::UNAVAILABLE,
        codes::UNSUPPORTED_IN_MODE,
        codes::MODULE_OFF,
        codes::MODULE_ABSENT,
    ];
    let link = [
        codes::LINK_INTERRUPTED,
        codes::TIMEOUT,
        HOST_NONE,
        HOST_UNREACHABLE,
        HOST_AMBIGUOUS,
    ];
    if code == codes::UNKNOWN_COMMAND.as_str() || code == codes::INVALID_ARGUMENTS.as_str() {
        STATUS_USAGE
    } else if refused.iter().any(|known| known.as_str() == code) {
        STATUS_REFUSED
    } else if link.iter().any(|known| known.as_str() == code) {
        STATUS_LINK
    } else {
        STATUS_FAILED
    }
}

/// Fixed (standard): the sequences of ECMA-48 (SGR) a terminal reads as a style: red, bold, and
/// back to plain.
const RED: &str = "\x1b[31m";
/// See [`RED`].
const BOLD: &str = "\x1b[1m";
/// See [`RED`].
const PLAIN: &str = "\x1b[0m";

/// How a text for a person is styled: in colour (`cli.color`), or plain.
#[derive(Clone, Copy)]
struct Style(bool);

impl Style {
    /// `text` written in `style`, when in colour.
    fn write(self, out: &mut String, style: &str, text: &str) {
        if self.0 {
            out.push_str(style);
            out.push_str(text);
            out.push_str(PLAIN);
        } else {
            out.push_str(text);
        }
    }
}

/// The envelope written for a person: its status, its result as `key: value` or a table, its
/// error and its hint; in colour when `colour` (`cli.color`): the error in red, the keys and the
/// heads of the columns in bold.
pub(crate) fn for_a_person(envelope: &[u8], colour: bool) -> String {
    let style = Style(colour);
    let Ok(value) = serde_json::from_slice::<Value>(envelope) else {
        return String::from_utf8_lossy(envelope).into_owned();
    };
    let mut out = String::new();
    if let Some(error) = value.get("error").filter(|error| !error.is_null()) {
        let said = format!(
            "error {}: {}",
            text_of(error.get("code")),
            text_of(error.get("message"))
        );
        style.write(&mut out, RED, &said);
        out.push('\n');
        if let Some(hint) = error.get("hint").and_then(Value::as_str) {
            out.push_str(&format!("hint: {hint}\n"));
        }
        return out;
    }
    match value.get("result") {
        Some(Value::Object(fields)) => write_object(&mut out, fields, style),
        Some(Value::Null) | None => {
            out.push_str(&format!("{}\n", text_of(value.get(RESULT_STATUS_KEY))));
        }
        Some(other) => out.push_str(&format!("{other}\n")),
    }
    out
}

/// A value as a person reads it: a text without its quotes.
fn text_of(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

/// `fields` as `key: value` lines; a list of objects as a table under its key.
fn write_object(out: &mut String, fields: &Map<String, Value>, style: Style) {
    for (key, value) in fields {
        style.write(out, BOLD, key);
        match value {
            Value::Array(rows) if rows.iter().all(Value::is_object) && !rows.is_empty() => {
                out.push_str(":\n");
                write_table(out, rows, style);
            }
            other => out.push_str(&format!(": {}\n", text_of(Some(other)))),
        }
    }
}

/// `rows`, objects, as a table: one column per key of the first, each as wide as its widest
/// cell, the heads of the columns in bold.
fn write_table(out: &mut String, rows: &[Value], style: Style) {
    let columns: Vec<&String> = rows
        .first()
        .and_then(Value::as_object)
        .map(|first| first.keys().collect())
        .unwrap_or_default();
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            columns
                .iter()
                .map(|column| text_of(row.get(column.as_str())))
                .collect()
        })
        .collect();
    let widths: Vec<usize> = columns
        .iter()
        .enumerate()
        .map(|(at, column)| {
            cells
                .iter()
                .map(|row| row[at].chars().count())
                .chain([column.chars().count()])
                .max()
                .unwrap_or_default()
        })
        .collect();
    let line = |out: &mut String, row: &[String], cell_style: Option<&str>| {
        let written: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        out.push_str("  ");
        let text = written.join("  ");
        match cell_style {
            Some(chosen) => style.write(out, chosen, text.trim_end()),
            None => out.push_str(text.trim_end()),
        }
        out.push('\n');
    };
    let header: Vec<String> = columns.iter().map(|column| (*column).clone()).collect();
    line(out, &header, Some(BOLD));
    for row in &cells {
        line(out, row, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = r#"{"format":"t3dd.catalog.v1","commands":[
        {"name":"frame.step","summary":"Step the world.","effect":"control",
         "input_schema":{"type":"object","properties":{
            "steps":{"type":"integer","description":"How many."},
            "label":{"type":"string"}}}},
        {"name":"command.provider.enable","summary":"Enable.","effect":"control",
         "input_schema":{"type":"object","properties":{"name":{"type":"string"}}}},
        {"name":"host.list","summary":"List.","effect":"observe",
         "input_schema":{"type":"object","properties":{}}},
        {"name":"confirmation.approve","summary":"Approve.","effect":"control",
         "input_schema":{"type":"object","properties":{"token":{"type":"string"}}}},
        {"name":"event.read","summary":"Read.","effect":"observe",
         "input_schema":{"type":"object","properties":{}}},
        {"name":"utcp.get_manual","summary":"Manual.","effect":"observe",
         "input_schema":{"type":"object","properties":{}}},
        {"name":"http.enable","summary":"On.","effect":"control",
         "input_schema":{"type":"object","properties":{}}},
        {"name":"http.disable","summary":"Off.","effect":"control",
         "input_schema":{"type":"object","properties":{}}},
        {"name":"host.launch","summary":"Launch.","effect":"control",
         "input_schema":{"type":"object","properties":{
            "program":{"type":"string"},"args":{"type":"array"},"attach":{"type":"string"}}}}]}"#;

    fn parsed(words: &[&str]) -> Result<Option<TerminalCall>, String> {
        let catalog = leak_catalog(CATALOG.as_bytes());
        let matches = cli_tree(catalog)
            .try_get_matches_from(words)
            .map_err(|error| error.to_string())?;
        call_of(&matches, catalog).map_err(|error| error.to_string())
    }

    /// A field is an option; its value is read after the type of its schema.
    #[test]
    fn a_command_of_the_catalogue_is_a_subcommand() -> Result<(), String> {
        let call = parsed(&["t3dd", "frame", "step", "--steps", "4", "--label", "12"])?;
        assert_eq!(
            call,
            Some(TerminalCall {
                name: "frame.step".to_owned(),
                args: r#"{"steps":4,"label":"12"}"#.to_owned()
            })
        );
        let deep = parsed(&["t3dd", "command", "provider", "enable", "--name", "dev"])?;
        assert_eq!(
            deep.map(|call| call.name),
            Some("command.provider.enable".to_owned())
        );
        Ok(())
    }

    /// `call` takes a name and `--args`; an option replaces the field of `--args`.
    #[test]
    fn call_takes_a_name_and_its_arguments() -> Result<(), String> {
        let call = parsed(&["t3dd", "call", "frame.step", "--args", r#"{"steps":2}"#])?;
        assert_eq!(
            call.map(|call| call.args),
            Some(r#"{"steps":2}"#.to_owned())
        );
        let refused = parsed(&["t3dd", "call", "frame.step", "--args", "[1]"]);
        assert!(refused.is_err_and(|error| error.contains("command.invalid_arguments")));
        Ok(())
    }

    /// A dry run is a `command.call` with `dry_run`.
    #[test]
    fn a_dry_run_goes_through_command_call() -> Result<(), String> {
        let call = parsed(&["t3dd", "frame", "step", "--steps", "1", "--dry-run"])?;
        assert_eq!(
            call,
            Some(TerminalCall {
                name: "command.call".to_owned(),
                args: r#"{"name":"frame.step","args":{"steps":1},"dry_run":true}"#.to_owned()
            })
        );
        Ok(())
    }

    /// A shortcut calls its command, its positional argument in its field.
    #[test]
    fn a_shortcut_calls_its_command() -> Result<(), String> {
        let call = parsed(&["t3dd", "confirm", "abc"])?;
        assert_eq!(
            call,
            Some(TerminalCall {
                name: "confirmation.approve".to_owned(),
                args: r#"{"token":"abc"}"#.to_owned()
            })
        );
        assert_eq!(
            parsed(&["t3dd", "hosts"])?.map(|call| call.name),
            Some("host.list".to_owned())
        );
        // The other words of a command under its domain.
        for (words, command) in [
            (["t3dd", "utcp", "manual"], "utcp.get_manual"),
            (["t3dd", "http", "on"], "http.enable"),
            (["t3dd", "http", "off"], "http.disable"),
        ] {
            assert_eq!(
                parsed(&words)?.map(|call| call.name),
                Some(command.to_owned()),
                "{words:?}"
            );
        }
        Ok(())
    }

    /// An unknown subcommand is refused by the tree.
    #[test]
    fn an_unknown_subcommand_is_refused() {
        assert!(parsed(&["t3dd", "frame", "jump"]).is_err());
    }

    /// The exit statuses of §3.12.1.
    #[test]
    fn the_exit_status_follows_the_envelope() {
        let envelope = |status: &str, code: &str| {
            format!(
                r#"{{"format":"t3dd.result.v1","status":"{status}","error":{{"code":"{code}","message":"m"}}}}"#
            )
        };
        assert_eq!(
            exit_status(br#"{"format":"t3dd.result.v1","status":"done"}"#),
            0
        );
        assert_eq!(
            exit_status(br#"{"format":"t3dd.result.v1","status":"unchanged"}"#),
            0
        );
        assert_eq!(
            exit_status(
                br#"{"format":"t3dd.result.v1","status":"done","result":{"status":"partial"}}"#
            ),
            5
        );
        assert_eq!(
            exit_status(envelope("failed", "command.internal").as_bytes()),
            1
        );
        assert_eq!(
            exit_status(envelope("failed", "command.unknown_command").as_bytes()),
            2
        );
        assert_eq!(
            exit_status(envelope("failed", "command.invalid_arguments").as_bytes()),
            2
        );
        assert_eq!(
            exit_status(envelope("failed", "command.permission_denied").as_bytes()),
            3
        );
        assert_eq!(
            exit_status(envelope("failed", "command.module_off").as_bytes()),
            3
        );
        assert_eq!(
            exit_status(envelope("failed", "link.interrupted").as_bytes()),
            4
        );
        assert_eq!(exit_status(envelope("failed", "host.none").as_bytes()), 4);
        assert_eq!(exit_status(b"not an envelope"), 1);
    }

    /// For a person: `key: value`, a list of objects as a table, an error with its hint.
    #[test]
    fn an_answer_is_written_for_a_person() {
        let written = for_a_person(
            br#"{"status":"done","result":{"folder":"/f","hosts":[{"pid":7,"kind":"game"},{"pid":12,"kind":"editor"}]}}"#,
            false,
        );
        assert_eq!(
            written,
            "folder: /f\nhosts:\n  pid  kind\n  7    game\n  12   editor\n"
        );
        let failed = for_a_person(
            br#"{"status":"failed","error":{"code":"host.none","message":"no host","hint":"launch one"}}"#,
            false,
        );
        assert_eq!(failed, "error host.none: no host\nhint: launch one\n");
    }

    /// In colour, the error is red and the keys bold; never so without it (`cli.color`).
    #[test]
    fn an_answer_for_a_person_is_in_colour_when_asked() {
        let failed = for_a_person(
            br#"{"status":"failed","error":{"code":"host.none","message":"no host"}}"#,
            true,
        );
        assert_eq!(failed, format!("{RED}error host.none: no host{PLAIN}\n"));
        let done = for_a_person(br#"{"status":"done","result":{"on":true}}"#, true);
        assert_eq!(done, format!("{BOLD}on{PLAIN}: true\n"));
    }

    /// A field named as an argument of the tool is read from its own option, never from the
    /// tool's: `name` of `call`, `args` of `--args`, `attach` of `--attach` (A1).
    #[test]
    fn a_field_named_as_an_argument_of_the_tool_is_read_apart() -> Result<(), String> {
        let call = parsed(&[
            "t3dd",
            "call",
            "command.provider.enable",
            "--args",
            r#"{"name":"dev"}"#,
        ])?;
        assert_eq!(
            call.map(|call| call.args),
            Some(r#"{"name":"dev"}"#.to_owned())
        );
        let launch = parsed(&["t3dd", "host", "launch", "--program", "p", "--attach", "12"])?;
        assert_eq!(
            launch.map(|call| call.args),
            Some(r#"{"program":"p"}"#.to_owned())
        );
        Ok(())
    }

    /// `--after` is read as a number by the tree: a word that is not one is refused, never read
    /// as 0.
    #[test]
    fn after_is_read_as_a_number() {
        let catalog = leak_catalog(CATALOG.as_bytes());
        let refused = cli_tree(catalog)
            .try_get_matches_from(["t3dd", "events", "follow", "--topics", "a", "--after", "x"]);
        assert!(refused.is_err());
    }

    /// Fixed (structure): the seed of the third composition of modules (C-8), written in the test.
    const COMPOSITION_SEED: u64 = 0x7d3d_0006;

    /// Fixed (test): the subcommand of help `clap` adds.
    const HELP: &str = "help";

    /// C-8 on three compositions of modules (every module, the foundation alone, a part drawn by a
    /// seed): every command of the catalogue is a subcommand of the terminal, and no domain of a
    /// module absent is one.
    #[test]
    #[ignore = "run by the command-parity step"]
    fn parity_terminal() -> t3dd_base::test_support::Outcome {
        use t3dd_command::test_support::surface_modules::{compositions, every, registry};
        for present in &compositions(COMPOSITION_SEED)? {
            let registry = registry(present, None)?;
            let catalog = leak_catalog(&registry.catalog().full);
            let tree = cli_tree(catalog);
            let names: Vec<&str> = catalog["commands"]
                .as_array()
                .ok_or("no commands")?
                .iter()
                .filter_map(|command| command["name"].as_str())
                .collect();
            assert_eq!(names.len(), registry.len(), "{present:?}");
            for name in &names {
                let mut node = &tree;
                for word in name.split('.') {
                    node = node
                        .find_subcommand(word)
                        .ok_or_else(|| format!("{name} is not a subcommand ({present:?})"))?;
                }
            }
            // The other way: every subcommand is a domain of a command, `call`, `help`, a shortcut or
            // the follow of a command of the catalogue, or an entry point of the process.
            for sub in tree.get_subcommands() {
                let word = sub.get_name();
                let known = word == CALL
                    || word == HELP
                    || (word == FOLLOW.0 && names.contains(&FOLLOW.2))
                    || SHORTCUTS.iter().any(|shortcut| {
                        shortcut.words == word && names.contains(&shortcut.command)
                    })
                    || PROCESS_ENTRY_POINTS.iter().any(|entry| entry.words == word)
                    || names
                        .iter()
                        .any(|name| name.split('.').next() == Some(word));
                assert!(
                    known,
                    "the subcommand {word} is no command of the catalogue"
                );
            }
            for absent in every().iter().filter(|module| !present.contains(module)) {
                assert!(
                    tree.find_subcommand(absent).is_none(),
                    "the domain of the absent module {absent} is a subcommand"
                );
            }
        }
        Ok(())
    }

    /// No field of a command, of the tool, of the foundation or of any module, is named like an
    /// option of the tool (`--args`, `--json`, `--attach`, `--launch`, the flags of the facade):
    /// such a field would be read from the tool's option, or given by `--args` alone. The guard of
    /// the names, on the whole catalogue the tests know, with nothing checked while the tool runs.
    #[test]
    fn no_field_is_named_like_an_option_of_the_tool() -> t3dd_base::test_support::Outcome {
        use t3dd_command::test_support::surface_modules::{every, registry};
        let modules = registry(every(), None)?;
        // The commands of the tool, in a registry of a host of the kind `tool`, as the tool's.
        let mut builder = t3dd_command::test_support::test_registry_builder(
            &[],
            t3dd_command::HostFacts {
                kind: t3dd_base::HostKind::Tool,
                ..t3dd_command::HostFacts::for_tests()
            },
        );
        for set in [
            &t3dd_command::CORE_SET,
            &crate::commands::tool_commands::SET,
        ] {
            builder.add_set(set).map_err(|error| error.to_string())?;
        }
        let tool = builder.freeze().map_err(|error| error.to_string())?;
        let mut clashes = Vec::new();
        for catalog in [&modules.catalog().full, &tool.catalog().full] {
            let catalog = leak_catalog(catalog);
            for command in commands(catalog) {
                for field in fields_of(command).into_iter().flat_map(Map::keys) {
                    // `command.call` is what `t3dd call <name> --args …` calls: its field `args`
                    // is that option, by design.
                    let by_design = name_of(command) == CALL_BY_NAME && field == ARGS;
                    if (field == ARGS || global_word(field)) && !by_design {
                        clashes.push(format!("{} ({field})", name_of(command)));
                    }
                }
            }
        }
        assert!(
            clashes.is_empty(),
            "fields named like an option: {clashes:?}"
        );
        Ok(())
    }
}
