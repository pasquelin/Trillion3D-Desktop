//! The gate as the surfaces of the tool see it (docs/design/commandes.md §3.1, §3.12; amendment
//! 27 point 2; amendment 43 point 9): [`ToolHost`] serves the commands of the tool's domains by
//! its own registry, and relays every other one to the host it is attached to. The catalogue the
//! surfaces read is the merge of the two, made once per pair of generations.
//!
//! A surface whose scopes are narrower than those the link gives the tool (MCP: read-only by
//! default, DEC-210) has them applied here, before anything is sent: the link carries no scope
//! asked by its client, so the tool, which is the gate of what it relays, refuses what is not
//! granted.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
use t3dd_base::MessageTemplate;
use t3dd_command::grammar::{domain_of, is_tool_domain};
use t3dd_command::{CommandError, Effect, Envelope, Grants, InvocationId, Registry, codes};
use t3dd_link::{ClientCall, LinkError};
use t3dd_mcp::{HostCall, McpHost};

use crate::codes::HOST_UNREACHABLE;
use crate::hosts::refusal;
use crate::remote::{RemoteHost, called_name};

/// Fixed (format): the key of the commands of a catalogue `t3dd.catalog.v1`.
const COMMANDS_KEY: &str = "commands";
/// Fixed (format): the key of the name of a command of a catalogue.
const NAME_KEY: &str = "name";
/// Fixed (format): the key of the class of effect of a command of a catalogue.
const EFFECT_KEY: &str = "effect";
/// Fixed (format): the key that says a command is reserved to `admin`.
const ADMIN_KEY: &str = "admin";

/// What a relayed command asks of the scopes of its caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Asks {
    effect: Effect,
    admin: bool,
}

/// The catalogue of today, merged, and what the scopes of a relayed call are read against.
struct Merged {
    /// The pair of generations it was made for: the tool's, the host's.
    generations: (u64, u64),
    /// The catalogue, as JSON.
    bytes: Arc<Vec<u8>>,
    /// What each command of the host asks.
    asks: HashMap<String, Asks>,
}

/// The gate of the tool: its registry, and the host it is attached to.
pub struct ToolHost {
    /// The gate of the registry of the tool.
    local: Box<dyn McpHost>,
    /// The registry of the tool: what writes the envelopes of the refusals made here.
    registry: Arc<Registry>,
    /// The host the tool is attached to.
    remote: Option<RemoteHost>,
    /// Where the catalogues of hosts are kept, by their fingerprints.
    cache: Option<std::path::PathBuf>,
    /// The scopes of the surface, applied to what is relayed; `None`: those the link gives (a
    /// terminal, whose person the host knows by the greeting).
    surface_grants: Option<Grants>,
    merged: Mutex<Option<Merged>>,
}

impl std::fmt::Debug for ToolHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolHost")
            .field("remote", &self.remote)
            .field("surface_grants", &self.surface_grants)
            .finish_non_exhaustive()
    }
}

/// The refusal of a call whose class is not granted to the surface.
static NOT_GRANTED: MessageTemplate = MessageTemplate::checked(
    "{command} is of the class {effect}, not granted to this connection",
    &["command", "effect"],
    Some(
        "grant the class by the scopes of the surface (mcp.grants, http.grants) or by --grant: a confirmation is not carried for such a connection yet",
    ),
    Some("setting.get"),
);

/// The refusal of a relayed call reserved to `admin`.
static NOT_ADMIN: MessageTemplate = MessageTemplate::checked(
    "{command} is reserved to admin, not granted to this connection",
    &["command"],
    Some(
        "grant admin by the scopes of the surface (mcp.grants, http.grants), or call it from a terminal",
    ),
    Some("setting.get"),
);

/// The refusal of a call with no answer in time.
static NO_ANSWER: MessageTemplate = MessageTemplate::checked(
    "the host gave no answer to {command} within cli.call_timeout_ms; it may still apply it",
    &["command"],
    Some("read the state before calling again, or raise cli.call_timeout_ms"),
    Some("job.list"),
);

/// The refusal of a call longer than the host reads.
static TOO_LONG: MessageTemplate = MessageTemplate::checked(
    "the call of {command} is {bytes} bytes, past the {most} bytes the host reads: nothing was sent",
    &["command", "bytes", "most"],
    Some("make its arguments smaller, or raise link.max_message_bytes of the host"),
    None,
);

/// The refusal of a host that refused the call.
static REFUSED: MessageTemplate = MessageTemplate::checked(
    "the host refused {command}: {code}: {message}",
    &["command", "code", "message"],
    None,
    None,
);

/// The refusal of a host not reached.
static LOST: MessageTemplate = MessageTemplate::checked(
    "the host is not reached for {command}: {why}",
    &["command", "why"],
    Some("`t3dd hosts` says which hosts answer"),
    Some("host.list"),
);

impl ToolHost {
    /// The gate of the tool over `local`, the gate of its registry `registry`, attached to
    /// `remote` when given; the catalogues of hosts kept in `cache`; the scopes `surface_grants`
    /// applied to what is relayed, when the surface is narrower than the link.
    pub fn new(
        local: Box<dyn McpHost>,
        registry: Arc<Registry>,
        remote: Option<RemoteHost>,
        cache: Option<std::path::PathBuf>,
        surface_grants: Option<Grants>,
    ) -> Self {
        Self {
            local,
            registry,
            remote,
            cache,
            surface_grants,
            merged: Mutex::new(None),
        }
    }

    /// The host the tool is attached to.
    pub fn remote(&self) -> Option<&RemoteHost> {
        self.remote.as_ref()
    }

    /// The host a call of `name` goes to: none for a command of the tool's domains (`host`,
    /// `http`, `utcp`, `mcp`, `cli`, `project`, and the provider `dev`), or when the tool is
    /// attached to none.
    fn relayed_to(&self, name: &str, args: &str) -> Option<&RemoteHost> {
        let remote = self.remote.as_ref()?;
        let called = called_name(name, args);
        (!is_tool_domain(domain_of(&called))).then_some(remote)
    }

    /// The catalogue of today, merged when it changed.
    fn merged(&self) -> Arc<Vec<u8>> {
        let generations = (
            self.local.generation(),
            self.remote.as_ref().map_or(0, RemoteHost::generation),
        );
        let mut merged = self.merged.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(today) = merged.as_ref()
            && today.generations == generations
        {
            return Arc::clone(&today.bytes);
        }
        let local = self.local.catalog();
        let made = match &self.remote {
            None => merge(&local, None, generations),
            Some(remote) => match remote.catalog(self.cache.as_deref()) {
                Ok(host) => merge(&local, Some(&host), generations),
                Err(error) => {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "the catalogue of the host is not read ({}): the tool lists its own commands only",
                        error.to_string().as_str()
                    );
                    merge(&local, None, (generations.0, u64::MAX))
                }
            },
        };
        let bytes = Arc::clone(&made.bytes);
        *merged = Some(made);
        bytes
    }

    /// What `name` asks of its caller, as the catalogue of the host says it.
    fn asks(&self, name: &str) -> Option<Asks> {
        self.merged();
        self.merged
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|merged| merged.asks.get(name).copied())
    }

    /// The envelope of a refusal made by the tool, of no call.
    pub fn refused(&self, error: CommandError) -> Vec<u8> {
        let mut envelope = Envelope::link_interrupted(InvocationId::NONE);
        envelope.error = Some(error);
        envelope.to_json(&self.registry).into_bytes()
    }

    /// The refusal of `call` by the scopes of the surface, when they do not admit it: one gate of
    /// the tool serves every surface of the process, with the scopes of a person; a narrower
    /// surface has its own applied here, before the call goes anywhere.
    fn refused_by_scopes(&self, call: &HostCall<'_>) -> Option<Vec<u8>> {
        let grants = self.surface_grants?;
        let called = called_name(call.name, call.args);
        let asks = self.asks(&called)?;
        if grants.admits(asks.effect) != Some(false) {
            return Some(self.refused(refusal(
                codes::PERMISSION_DENIED,
                &NOT_GRANTED,
                &[
                    ("command", called.into_owned()),
                    ("effect", asks.effect.as_str().to_owned()),
                ],
            )));
        }
        (asks.admin && !grants.admin()).then(|| {
            self.refused(refusal(
                codes::PERMISSION_DENIED,
                &NOT_ADMIN,
                &[("command", called.into_owned())],
            ))
        })
    }

    /// Relays `call` to `remote`. A call its client cancelled before it is sent is never sent,
    /// and answers nothing; once sent, its job is cancelled by `job.cancel`, which the server of
    /// MCP calls and which is relayed as any call.
    fn relay(&self, remote: &RemoteHost, call: &HostCall<'_>) -> Vec<u8> {
        if call
            .cancelled
            .is_some_and(|cancelled| cancelled.load(std::sync::atomic::Ordering::Acquire))
        {
            return Vec::new();
        }
        let called = called_name(call.name, call.args);
        match remote.call(&ClientCall::new(call.name, call.args)) {
            Ok(envelope) => envelope,
            Err(error) => self.link_failed(&called, error),
        }
    }

    /// The envelope of a call the link did not carry to its answer.
    fn link_failed(&self, command: &str, error: LinkError) -> Vec<u8> {
        let command = command.to_owned();
        let error = match error {
            LinkError::Interrupted => {
                return Envelope::link_interrupted(InvocationId::NONE)
                    .to_json(&self.registry)
                    .into_bytes();
            }
            LinkError::TimedOut => refusal(codes::TIMEOUT, &NO_ANSWER, &[("command", command)]),
            LinkError::TooLarge { bytes, most } => refusal(
                codes::LIMIT_EXCEEDED,
                &TOO_LONG,
                &[
                    ("command", command),
                    ("bytes", bytes.to_string()),
                    ("most", most.to_string()),
                ],
            ),
            LinkError::Refused { code, message } => refusal(
                codes::REFUSED_BY_HOST,
                &REFUSED,
                &[("command", command), ("code", code), ("message", message)],
            ),
            other => refusal(
                HOST_UNREACHABLE,
                &LOST,
                &[("command", command), ("why", other.to_string())],
            ),
        };
        self.refused(error)
    }
}

/// The catalogue of the host `host` with the commands of the tool's domains of `local` in place of
/// its own of those domains — `local` alone without a host —, and what each command asks of its
/// caller. A catalogue that cannot be read gives the other alone.
fn merge(local: &[u8], host: Option<&[u8]>, generations: (u64, u64)) -> Merged {
    let commands_of = |bytes: &[u8]| -> Option<(serde_json::Map<String, Value>, Vec<Value>)> {
        let Value::Object(mut catalog) = serde_json::from_slice::<Value>(bytes).ok()? else {
            return None;
        };
        let Some(Value::Array(commands)) = catalog.remove(COMMANDS_KEY) else {
            return None;
        };
        Some((catalog, commands))
    };
    let tool_command = |command: &Value| is_tool_domain(domain_of(name_of(command)));
    let Some((local_catalog, local_commands)) = commands_of(local) else {
        return Merged {
            generations,
            bytes: Arc::new(local.to_vec()),
            asks: HashMap::new(),
        };
    };
    let (mut catalog, commands, bytes) = match host.and_then(commands_of) {
        Some((catalog, host_commands)) => {
            let commands: Vec<Value> = host_commands
                .into_iter()
                .filter(|command| !tool_command(command))
                .chain(local_commands.into_iter().filter(tool_command))
                .collect();
            (catalog, commands, None)
        }
        None => (local_catalog, local_commands, Some(local.to_vec())),
    };
    let asks = asks_of(&commands);
    let bytes = bytes.unwrap_or_else(|| {
        catalog.insert(COMMANDS_KEY.to_owned(), Value::Array(commands));
        serde_json::to_vec(&Value::Object(catalog)).unwrap_or_else(|_| local.to_vec())
    });
    Merged {
        generations,
        bytes: Arc::new(bytes),
        asks,
    }
}

/// The name of a command of a catalogue.
fn name_of(command: &Value) -> &str {
    command
        .get(NAME_KEY)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// What each command of `commands` asks of its caller: its class, and `admin`.
fn asks_of(commands: &[Value]) -> HashMap<String, Asks> {
    commands
        .iter()
        .filter_map(|command| {
            let effect = command
                .get(EFFECT_KEY)
                .and_then(Value::as_str)
                .and_then(Effect::parse)?;
            let admin = command
                .get(ADMIN_KEY)
                .and_then(Value::as_bool)
                .unwrap_or(false);
            Some((name_of(command).to_owned(), Asks { effect, admin }))
        })
        .collect()
}

impl McpHost for ToolHost {
    fn generation(&self) -> u64 {
        self.local
            .generation()
            .wrapping_add(self.remote.as_ref().map_or(0, RemoteHost::generation))
    }

    fn catalog(&self) -> Vec<u8> {
        self.merged().as_ref().clone()
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        if let Some(refused) = self.refused_by_scopes(call) {
            return refused;
        }
        match self.relayed_to(call.name, call.args) {
            Some(remote) => self.relay(remote, call),
            None => self.local.call(call),
        }
    }

    fn call_value(&self, call: &HostCall<'_>) -> Value {
        if let Some(refused) = self.refused_by_scopes(call) {
            return serde_json::from_slice(&refused).unwrap_or(Value::Null);
        }
        match self.relayed_to(call.name, call.args) {
            Some(remote) => {
                serde_json::from_slice(&self.relay(remote, call)).unwrap_or(Value::Null)
            }
            None => self.local.call_value(call),
        }
    }

    fn call_cancelled(&self, cancelled: &AtomicBool) {
        self.local.call_cancelled(cancelled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: &str = r#"{"format":"t3dd.catalog.v1","commands":[
        {"name":"session.info","effect":"observe"},
        {"name":"host.list","effect":"observe"}]}"#;
    const HOST: &str = r#"{"format":"t3dd.catalog.v1","fingerprint":"f","commands":[
        {"name":"session.info","effect":"observe"},
        {"name":"frame.step","effect":"control"},
        {"name":"link.connection.close","effect":"control","admin":true}]}"#;

    /// The merge keeps the host's commands and adds the tool's domains, each once.
    #[test]
    fn the_catalogue_merges_the_host_and_the_tool() -> Result<(), serde_json::Error> {
        let merged = merge(LOCAL.as_bytes(), Some(HOST.as_bytes()), (1, 2));
        let read: Value = serde_json::from_slice(&merged.bytes)?;
        let names: Vec<&str> = read[COMMANDS_KEY]
            .as_array()
            .map(|commands| {
                commands
                    .iter()
                    .filter_map(|c| c[NAME_KEY].as_str())
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            names,
            [
                "session.info",
                "frame.step",
                "link.connection.close",
                "host.list"
            ]
        );
        assert_eq!(read["fingerprint"], "f");
        assert_eq!(
            merged.asks.get("frame.step"),
            Some(&Asks {
                effect: Effect::Control,
                admin: false
            })
        );
        assert_eq!(
            merged
                .asks
                .get("link.connection.close")
                .map(|asks| asks.admin),
            Some(true)
        );
        Ok(())
    }

    /// A catalogue of the host that cannot be read leaves the tool's alone.
    #[test]
    fn an_unreadable_catalogue_of_the_host_leaves_the_tools() {
        let merged = merge(LOCAL.as_bytes(), Some(b"not json"), (1, 2));
        assert_eq!(merged.bytes.as_slice(), LOCAL.as_bytes());
        assert_eq!(merged.asks.len(), 2, "the tool's own commands are read");
    }
}
