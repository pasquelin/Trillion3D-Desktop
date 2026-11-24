//! What the tests of the MCP surface share: modules declared with the macros as a game
//! declares its own, a host over a real registry in the process, and a client of each server.

use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};
use t3dd_base::{HostKind, HostProfile, HostSet, KnownModule, ModuleName, SessionSeed};
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, CallTicket, Capabilities, CommandSet,
    CommandSettingsValues, HostFacts, Registry, RegistryBuilder, ShippedOutput, command_args,
    command_result, command_set,
};
use t3dd_mcp::{HostCall, McpHost, McpServer, McpSettings};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines};
use tokio::task::JoinHandle;

pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The arguments of a move.
#[command_args]
#[reflect(name = "garden.move_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MoveArgs {
    /// The plant to move.
    pub plant: String,
    /// How far, in meters.
    #[reflect(range(0.0..=100.0))]
    pub meters: f32,
}

/// A count.
#[command_result]
#[reflect(name = "garden.count", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Count {
    /// How many.
    pub count: u32,
}

/// The module `garden`: a read, a change of a state, an edit of a document.
#[command_set(module = "garden")]
pub mod garden {
    use t3dd_command::{CommandError, ControlCtx, EditCtx, NoArgs, NoResult, ObserveCtx, Plan};

    use super::{Count, MoveArgs};

    /// Count the plants.
    #[command(name = "garden.plant.list", effect = observe, phase = immediate,
              example(args = "{}", result = r#"{"count": 0}"#))]
    fn list(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Count, CommandError> {
        Ok(Count::default())
    }

    /// Water the garden.
    #[command(name = "garden.water.run", effect = control, idempotent, example(args = "{}"))]
    fn water(_args: &NoArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `garden.water.run` would change.
    #[plan]
    fn water_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Move a plant.
    #[command(name = "garden.plant.move", effect = edit, undo = step,
              example(args = r#"{"plant": "rose", "meters": 2.5}"#))]
    fn move_plant(_args: &MoveArgs, _ctx: &mut EditCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `garden.plant.move` would change.
    #[plan]
    fn move_plant_plan(_args: &MoveArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// The module `weather`: one read.
#[command_set(module = "weather")]
pub mod weather {
    use t3dd_command::{CommandError, NoArgs, ObserveCtx};

    use super::Count;

    /// Count the clouds.
    #[command(name = "weather.cloud.list", effect = observe, phase = immediate,
              example(args = "{}"))]
    fn clouds(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Count, CommandError> {
        Ok(Count::default())
    }
}

/// The module `archive`: a write of files and a destruction.
#[command_set(module = "archive")]
pub mod archive {
    use t3dd_command::{CommandError, DestroyCtx, NoArgs, NoResult, ObserveCtx, PersistCtx, Plan};

    /// Save the archive.
    #[command(name = "archive.save", effect = persist, example(args = "{}"))]
    fn save(_args: &NoArgs, _ctx: &mut PersistCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `archive.save` would change.
    #[plan]
    fn save_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Destroy the archive.
    #[command(name = "archive.destroy", effect = destroy, example(args = "{}"))]
    fn destroy(_args: &NoArgs, _ctx: &mut DestroyCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `archive.destroy` would change.
    #[plan]
    fn destroy_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// The modules of the tests and their sets: every module the engine of the tests knows.
pub const MODULES: [(&str, &CommandSet); 3] = [
    ("garden", &garden::SET),
    ("weather", &weather::SET),
    ("archive", &archive::SET),
];

/// The directory of the modules of the tests.
static DIRECTORY: &[KnownModule] = &[
    KnownModule {
        name: ModuleName("garden"),
        extra_domains: &[],
        hosts: HostSet::of(&HostKind::ALL),
    },
    KnownModule {
        name: ModuleName("weather"),
        extra_domains: &[],
        hosts: HostSet::of(&HostKind::ALL),
    },
    KnownModule {
        name: ModuleName("archive"),
        extra_domains: &[],
        hosts: HostSet::of(&HostKind::ALL),
    },
];

/// The facts of the host of the tests.
fn host() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0x4),
        steps_per_second: 120,
        project_fingerprint: 0x0c4,
    }
}

/// A registry of the foundation and of the modules `present`, frozen after `previous` when
/// one is given (a hot reload: a new generation).
pub fn registry(
    present: &[&str],
    previous: Option<&Registry>,
) -> Result<Registry, Box<dyn std::error::Error>> {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings, host());
    builder.add_set(&t3dd_command::CORE_SET)?;
    for (module, set) in MODULES {
        if present.contains(&module) {
            builder.add_set(set)?;
        }
    }
    if let Some(previous) = previous {
        builder.after(previous);
    }
    Ok(builder.freeze()?)
}

/// What the host of the tests holds: the registry and the connection of MCP to it.
pub struct Held {
    pub registry: Registry,
    pub source: CallSource,
    /// The context of trace of the last call, as the gate received it.
    pub last_trace: Option<String>,
}

/// A host over a registry in the process: the connection of MCP is a source of origin `link`,
/// of an agent, with the scopes of the settings. The test keeps a handle on it to reload the
/// registry or to act as a person.
#[derive(Clone)]
pub struct RegistryHost(pub Arc<Mutex<Held>>);

impl RegistryHost {
    pub fn new(registry: Registry, settings: &McpSettings) -> Self {
        let source = CallSource::new(
            7,
            CallOrigin::Link,
            settings.grants(),
            (AuthorKind::Agent, 3),
            false,
        );
        Self(Arc::new(Mutex::new(Held {
            registry,
            source,
            last_trace: None,
        })))
    }

    pub fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl McpHost for RegistryHost {
    fn generation(&self) -> u64 {
        self.held().registry.generation()
    }

    fn catalog(&self) -> Vec<u8> {
        self.held().registry.catalog().full.clone()
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        let mut held = self.held();
        let Held {
            registry,
            source,
            last_trace,
        } = &mut *held;
        *last_trace = call.trace.map(|trace| trace.traceparent().to_owned());
        // What a person approved since: taken again by this connection, which may call it now.
        let _answered = registry.service_waits(source);
        let mut request = CallRequest::json(call.name, call.args).wait(call.wait_ms);
        if call.dry_run {
            request = request.dry_run();
        }
        if let Some(key) = call.request_key {
            request = request.key(key);
        }
        match registry.call(source, request) {
            CallTicket::Ready(envelope) => envelope.to_json(registry).into_bytes(),
            // No boundary runs in these tests: what waits for one stays pending.
            CallTicket::Queued(_) => {
                json!({"format": "t3dd.result.v1", "status": "pending", "result": null})
                    .to_string()
                    .into_bytes()
            }
        }
    }
}

/// A person approves the confirmation of `token` at the interface.
pub fn approve(registry: &Registry, token: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let mut person = CallSource::interface(1);
    let args = json!({"token": token}).to_string();
    let answer = registry
        .call(
            &mut person,
            CallRequest::json("confirmation.approve", &args),
        )
        .ready()
        .ok_or("an answer now")?;
    Ok(serde_json::from_str(&answer.to_json(registry))?)
}

/// A request of JSON-RPC.
pub fn request(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

/// The `_meta` of a request of the revision `2026-07-28`.
pub fn meta_latest() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": {"name": "test", "version": "1"},
    })
}

/// Which server a test drives.
#[derive(Clone, Copy, Debug)]
pub enum Served {
    /// Our minimal server.
    PlanB,
    /// The server on `rmcp`.
    Rmcp,
}

/// The lines of `messages`, one message a line, as a client writes them.
pub fn input_of(messages: &[Value]) -> Vec<u8> {
    let mut input = Vec::new();
    for message in messages {
        input.extend(format!("{message}\n").into_bytes());
    }
    input
}

/// The messages of `written`, one per line.
pub fn lines_of(written: &[u8]) -> Result<Vec<Value>, serde_json::Error> {
    written
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(serde_json::from_slice)
        .collect()
}

/// Every message the plan B writes for `message` alone, the notifications before its answer;
/// `server` is kept for the next one.
pub fn plan_b_exchange(
    server: &mut McpServer,
    message: &Value,
) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let input = input_of(std::slice::from_ref(message));
    let mut written = Vec::new();
    t3dd_mcp::serve_lines(server, &mut input.as_slice(), &mut written)?;
    Ok(lines_of(&written)?)
}

/// The bytes a pipe of the tests holds.
const PIPE: usize = 1 << 20;

/// A client of the server on `rmcp`, over two pipes of the tests.
struct RmcpClient {
    to_server: DuplexStream,
    from_server: Lines<BufReader<DuplexStream>>,
    serving: JoinHandle<std::io::Result<()>>,
}

impl RmcpClient {
    /// Serves `server` on `rmcp`; called within the runtime of [`on_rmcp`].
    fn open(server: McpServer) -> Self {
        let (to_server, server_in) = tokio::io::duplex(PIPE);
        let (server_out, from_server) = tokio::io::duplex(PIPE);
        let serving = tokio::spawn(t3dd_mcp::serve_rmcp(
            server,
            Box::new(server_in),
            Box::new(server_out),
        ));
        Self {
            to_server,
            from_server: BufReader::new(from_server).lines(),
            serving,
        }
    }

    /// Writes `input`, whole, to the server.
    async fn send(&mut self, input: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
        self.to_server.write_all(input).await?;
        self.to_server.flush().await?;
        Ok(())
    }

    /// The next message the server writes.
    async fn next_message(&mut self) -> Result<Value, Box<dyn std::error::Error>> {
        let line = self.from_server.next_line().await?.ok_or("an answer")?;
        Ok(serde_json::from_str(&line)?)
    }

    /// The messages the server writes up to the answer to `id`, that answer included.
    async fn until_answer(&mut self, id: &Value) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
        let mut got = Vec::new();
        loop {
            let value = self.next_message().await?;
            let done = value.get("id") == Some(id);
            got.push(value);
            if done {
                return Ok(got);
            }
        }
    }

    /// Ends the input and waits for the server to stop, its output still read.
    async fn close(self) -> Result<(), Box<dyn std::error::Error>> {
        let Self {
            mut to_server,
            from_server,
            serving,
        } = self;
        to_server.shutdown().await?;
        drop(to_server);
        serving.await??;
        drop(from_server);
        Ok(())
    }
}

/// Runs `client` on a runtime of its own, as the tool runs `rmcp`.
fn on_rmcp<T>(
    client: impl Future<Output = Result<T, Box<dyn std::error::Error>>>,
) -> Result<T, Box<dyn std::error::Error>> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(client)
}

/// Every message `server` writes for each of `messages`, in order, the notifications before
/// their answer; a client of the server `served` over a stream of lines. Each request waits
/// for its answer before the next one is sent.
pub fn session(
    served: Served,
    server: McpServer,
    messages: &[Value],
) -> Result<Vec<Vec<Value>>, Box<dyn std::error::Error>> {
    match served {
        Served::PlanB => {
            let mut server = server;
            messages
                .iter()
                .map(|message| plan_b_exchange(&mut server, message))
                .collect()
        }
        Served::Rmcp => on_rmcp(async move {
            let mut client = RmcpClient::open(server);
            let mut out = Vec::new();
            for message in messages {
                client
                    .send(&input_of(std::slice::from_ref(message)))
                    .await?;
                out.push(match message.get("id") {
                    Some(id) => client.until_answer(id).await?,
                    None => Vec::new(),
                });
            }
            client.close().await?;
            Ok(out)
        }),
    }
}

/// The answer among `lines`: the message with an identifier.
pub fn answer_of(lines: &[Value]) -> Result<&Value, Box<dyn std::error::Error>> {
    Ok(lines
        .iter()
        .find(|line| line.get("id").is_some())
        .ok_or("an answer")?)
}

/// The request `tools/list` of the revision `2026-07-28` for the page at `cursor`.
fn list_page(id: u64, cursor: Option<&str>) -> Value {
    let mut params = json!({"_meta": meta_latest()});
    if let Some(cursor) = cursor {
        params["cursor"] = Value::from(cursor);
    }
    request(id, "tools/list", params)
}

/// Adds the tools of the page `answer` to `tools`; the cursor of the next page, if any.
fn take_page(answer: &Value, tools: &mut Vec<Value>) -> Option<String> {
    let page = &answer["result"];
    tools.extend(page["tools"].as_array().cloned().unwrap_or_default());
    page["nextCursor"].as_str().map(str::to_owned)
}

/// Every tool `tools/list` gives, page after page, each cursor read from the page before.
pub fn every_tool(
    served: Served,
    server: McpServer,
) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let mut tools = Vec::new();
    let mut cursor: Option<String> = None;
    match served {
        Served::PlanB => {
            let mut server = server;
            loop {
                let lines = plan_b_exchange(&mut server, &list_page(1, cursor.as_deref()))?;
                cursor = take_page(answer_of(&lines)?, &mut tools);
                if cursor.is_none() {
                    return Ok(tools);
                }
            }
        }
        Served::Rmcp => on_rmcp(async move {
            let mut client = RmcpClient::open(server);
            for id in 1_u64.. {
                let page = list_page(id, cursor.as_deref());
                client.send(&input_of(std::slice::from_ref(&page))).await?;
                let lines = client.until_answer(&page["id"]).await?;
                cursor = take_page(answer_of(&lines)?, &mut tools);
                if cursor.is_none() {
                    break;
                }
            }
            client.close().await?;
            Ok(tools)
        }),
    }
}

/// Every answer `server` writes to `messages`, sent all at once, in the order they come: a
/// later request may be answered before an earlier one that waits.
pub fn session_unwaited(
    served: Served,
    server: McpServer,
    messages: &[Value],
) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let input = input_of(messages);
    let is_answer = |line: &Value| line.get("id").is_some();
    match served {
        Served::PlanB => {
            let mut server = server;
            let mut written = Vec::new();
            t3dd_mcp::serve_lines(&mut server, &mut input.as_slice(), &mut written)?;
            Ok(lines_of(&written)?.into_iter().filter(is_answer).collect())
        }
        Served::Rmcp => {
            let requests = messages
                .iter()
                .filter(|&message| is_answer(message))
                .count();
            on_rmcp(async move {
                let mut client = RmcpClient::open(server);
                client.send(&input).await?;
                let mut got = Vec::new();
                while got.len() < requests {
                    let value = client.next_message().await?;
                    if is_answer(&value) {
                        got.push(value);
                    }
                }
                client.close().await?;
                Ok(got)
            })
        }
    }
}
