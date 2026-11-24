//! The MCP surface over real registries, on both servers (`rmcp` and the plan B), through
//! standard input and output as `t3dd mcp` serves it (docs/design/commandes.md §3.12.2, §12):
//!
//! - `stdio_session_on_both_servers`: the handshake of `2025-11-25`, the discovery of
//!   `2026-07-28`, a list, a call, a refusal, the same on both servers;
//! - `mcp_default_is_read_only`, `destroy_from_mcp_needs_confirmation`: a connection of MCP
//!   with the default settings changes nothing without a person (DEC-210);
//! - `new_tool_needs_approval`: a command frozen after the connection opened waits for a
//!   person at its first call, then is called;
//! - `mcp_list_pages_prebuilt`: a list serializes nothing; a new catalogue makes new pages;
//! - `mcp_search_mode_under_8k`: the initial exchange of the mode `search` stays under 8 KiB,
//!   whatever the catalogue;
//! - `parity_mcp_schemas` (C-8, run by the command-parity step): for three compositions of
//!   modules, on both servers, each command present is a tool with the schemas of the
//!   catalogue and the hints of its class, no command of an absent module is one, and its
//!   domain answers `command.module_absent`.

mod common;

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use common::{
    MODULES, Outcome, RegistryHost, Served, answer_of, approve, every_tool, meta_latest, registry,
    request, session, session_unwaited,
};
use serde_json::{Value, json};
use t3dd_command::{envelope_schema, grammar::domain_of};
use t3dd_mcp::{
    Exposure, HostCall, HttpExchange, McpHost, McpServer, McpSettings, answer_http, serve_lines,
};

const BOTH: [Served; 2] = [Served::PlanB, Served::Rmcp];

/// A server over a registry of the foundation and of `present`, under `settings`; and the
/// handle on its host.
fn mcp_over(
    present: &[&str],
    settings: McpSettings,
) -> Result<(McpServer, RegistryHost), Box<dyn std::error::Error>> {
    let host = RegistryHost::new(registry(present, None)?, &settings);
    Ok((McpServer::new(Box::new(host.clone()), settings), host))
}

/// Settings that list every tool, `size` a page.
fn all_by(size: u32) -> Result<McpSettings, Box<dyn std::error::Error>> {
    Ok(McpSettings::default()
        .with_exposure(Exposure::All)
        .with_list_page_size(size)?)
}

/// A call of the tool `name` with `arguments`, in a session opened by `initialize`.
fn call(id: u64, name: &str, arguments: Value) -> Value {
    request(
        id,
        "tools/call",
        json!({"name": name, "arguments": arguments}),
    )
}

/// A call of the tool `name` with `arguments`, of the revision `2026-07-28`: no session.
fn call_latest(id: u64, name: &str, arguments: Value) -> Value {
    request(
        id,
        "tools/call",
        json!({"name": name, "arguments": arguments, "_meta": meta_latest()}),
    )
}

/// The `_meta` of the revision `2026-07-28`, with `more`.
fn meta_with(more: Value) -> Value {
    let mut meta = meta_latest();
    if let (Some(meta), Value::Object(more)) = (meta.as_object_mut(), more) {
        meta.extend(more);
    }
    meta
}

#[test]
fn stdio_session_on_both_servers() -> Outcome {
    let mut seen = Vec::new();
    for served in BOTH {
        let (server, _host) = mcp_over(&["garden"], McpSettings::default())?;
        let messages = [
            request(
                1,
                "initialize",
                json!({"protocolVersion": "2025-11-25",
                "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}),
            ),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            request(2, "tools/list", json!({})),
            call(3, "session.info", json!({})),
            call(4, "nowhere.list", json!({})),
            request(5, "server/discover", json!({"_meta": meta_latest()})),
            request(6, "tools/list", json!({"_meta": meta_latest()})),
            call(7, "garden.plant.list", json!({"unknown": 1})),
        ];
        let lines = session(served, server, &messages)?;
        let initialized = &answer_of(&lines[0])?["result"];
        assert_eq!(initialized["protocolVersion"], "2025-11-25", "{served:?}");
        assert_eq!(initialized["capabilities"]["tools"]["listChanged"], true);
        assert!(
            lines[1].is_empty(),
            "{served:?}: a notification gets no answer"
        );
        let listed = &answer_of(&lines[2])?["result"];
        assert!(listed.get("resultType").is_none(), "{served:?}: {listed}");
        let names: Vec<&Value> = listed["tools"]
            .as_array()
            .ok_or("tools")?
            .iter()
            .map(|tool| &tool["name"])
            .collect();
        assert!(names.contains(&&json!("command.search")), "{names:?}");
        let info = &answer_of(&lines[3])?["result"];
        assert_eq!(info["isError"], false, "{served:?}: {info}");
        assert_eq!(info["structuredContent"]["status"], "done");
        assert_eq!(info["structuredContent"]["format"], "t3dd.result.v1");
        let copied: Value =
            serde_json::from_str(info["content"][0]["text"].as_str().ok_or("text")?)?;
        assert_eq!(copied["status"], "done");
        let unknown = &answer_of(&lines[4])?["error"];
        assert_eq!(unknown["code"], -32602, "{served:?}: {unknown}");
        assert_eq!(unknown["data"]["error"]["code"], "command.unknown_command");
        let discovered = &answer_of(&lines[5])?["result"];
        assert_eq!(
            discovered["supportedVersions"],
            json!(["2026-07-28", "2025-11-25"])
        );
        assert_eq!(discovered["capabilities"]["tools"]["listChanged"], true);
        let latest = &answer_of(&lines[6])?["result"];
        assert_eq!(latest["resultType"], "complete", "{served:?}");
        assert_eq!(latest["tools"], listed["tools"]);
        assert_eq!(latest["cacheScope"], "private");
        let refused = &answer_of(&lines[7])?["result"];
        assert_eq!(refused["isError"], true, "{served:?}: {refused}");
        assert_eq!(
            refused["structuredContent"]["error"]["code"],
            "command.invalid_arguments"
        );
        seen.push((listed.clone(), info["structuredContent"]["result"].clone()));
    }
    assert_eq!(
        seen[0], seen[1],
        "both servers give the same list and results"
    );
    Ok(())
}

#[test]
fn plan_b_refuses_what_is_not_a_request() -> Outcome {
    let (mut server, _host) = mcp_over(&[], McpSettings::default())?;
    let mut input: &[u8] = b"{not json\n{\"jsonrpc\":\"2.0\",\"id\":1}\n\
        {\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"prompts/list\"}\n\
        {\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/list\",\"params\":{\"cursor\":\"0-9\"}}\n\
        {\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/list\",\"params\":{\"_meta\":\
        {\"io.modelcontextprotocol/protocolVersion\":\"2099-01-01\"}}}\n";
    let mut output = Vec::new();
    serve_lines(&mut server, &mut input, &mut output)?;
    let codes: Vec<Value> = output
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice::<Value>(line).map(|v| v["error"]["code"].clone()))
        .collect::<Result<_, _>>()?;
    assert_eq!(codes, [-32700, -32600, -32601, -32602, -32022]);
    Ok(())
}

/// The code of the error of the envelope of a result.
fn code_of(answer: &Value) -> &Value {
    &answer["result"]["structuredContent"]["error"]["code"]
}

#[test]
fn mcp_default_is_read_only() -> Outcome {
    for served in BOTH {
        let (server, host) = mcp_over(&["garden"], McpSettings::default())?;
        let lines = session(
            served,
            server,
            &[
                call_latest(
                    1,
                    "garden.plant.move",
                    json!({"plant": "rose", "meters": 1.0}),
                ),
                call_latest(2, "garden.water.run", json!({})),
                call_latest(3, "garden.plant.list", json!({})),
                call_latest(4, "confirmation.list", json!({})),
            ],
        )?;
        for rank in [0, 1] {
            let answer = answer_of(&lines[rank])?;
            assert_eq!(
                code_of(answer),
                "command.needs_confirmation",
                "{served:?}: {answer}"
            );
            assert_eq!(answer["result"]["isError"], true);
        }
        let read = answer_of(&lines[2])?;
        assert_eq!(
            read["result"]["structuredContent"]["status"], "done",
            "{served:?}"
        );
        // Both changes wait for a person: none was applied.
        let waiting = &answer_of(&lines[3])?["result"]["structuredContent"]["result"];
        assert_eq!(
            waiting["confirmations"].as_array().map(Vec::len),
            Some(2),
            "{served:?}: {waiting}"
        );
        drop(host);
    }
    Ok(())
}

#[test]
fn destroy_from_mcp_needs_confirmation() -> Outcome {
    for served in BOTH {
        let (server, _host) = mcp_over(&["archive"], McpSettings::default())?;
        let lines = session(
            served,
            server,
            &[call_latest(1, "archive.destroy", json!({}))],
        )?;
        let answer = answer_of(&lines[0])?;
        assert_eq!(
            code_of(answer),
            "command.needs_confirmation",
            "{served:?}: {answer}"
        );
    }
    Ok(())
}

#[test]
fn new_tool_needs_approval() -> Outcome {
    let settings = all_by(1_000)?;
    let (mut server, host) = mcp_over(&[], settings)?;
    let script = |message: Value,
                  server: &mut McpServer|
     -> Result<Vec<Value>, Box<dyn std::error::Error>> {
        let input = format!("{message}\n").into_bytes();
        let mut written = Vec::new();
        serve_lines(server, &mut input.as_slice(), &mut written)?;
        Ok(written
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
            .map(serde_json::from_slice)
            .collect::<Result<_, _>>()?)
    };
    let first = script(call(1, "session.info", json!({})), &mut server)?;
    assert_eq!(answer_of(&first)?["result"]["isError"], false);
    // The host freezes a new catalogue: the module `weather` comes in.
    {
        let mut held = host.held();
        let reloaded = registry(&["weather"], Some(&held.registry))?;
        held.registry = reloaded;
    }
    let listed = script(request(2, "tools/list", json!({})), &mut server)?;
    assert_eq!(
        listed[0]["method"], "notifications/tools/list_changed",
        "the client is told before its list: {listed:?}"
    );
    assert!(
        answer_of(&listed)?["result"]["tools"]
            .as_array()
            .ok_or("tools")?
            .iter()
            .any(|tool| tool["name"] == "weather.cloud.list")
    );
    let new = script(call(3, "weather.cloud.list", json!({})), &mut server)?;
    let refused = answer_of(&new)?;
    assert_eq!(code_of(refused), "command.needs_confirmation", "{refused}");
    // A person approves it: the connection may call it from now on.
    let token = refused["result"]["structuredContent"]["error"]["details"]["token"]
        .as_str()
        .ok_or("a token")?
        .to_owned();
    let approved = approve(&host.held().registry, &token)?;
    assert_eq!(approved["status"], "done", "{approved}");
    let again = script(call(4, "weather.cloud.list", json!({})), &mut server)?;
    assert_eq!(
        answer_of(&again)?["result"]["structuredContent"]["status"],
        "done",
        "{again:?}"
    );
    Ok(())
}

#[test]
fn mcp_list_pages_prebuilt() -> Outcome {
    let (mut server, host) = mcp_over(&["garden", "archive"], all_by(3)?)?;
    let list = |server: &mut McpServer| -> Result<Vec<u8>, std::io::Error> {
        let mut input: &[u8] = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n";
        let mut written = Vec::new();
        serve_lines(server, &mut input, &mut written)?;
        Ok(written)
    };
    let first = list(&mut server)?;
    assert_eq!(server.page_builds(), 1);
    let second = list(&mut server)?;
    assert_eq!(server.page_builds(), 1, "a list serializes nothing");
    assert_eq!(first, second);
    {
        let mut held = host.held();
        let reloaded = registry(&["garden"], Some(&held.registry))?;
        held.registry = reloaded;
    }
    let third = list(&mut server)?;
    assert_eq!(server.page_builds(), 2, "a new catalogue makes new pages");
    assert_ne!(first, third);
    Ok(())
}

/// The bytes of an initial exchange allowed in the mode `search` (docs/design/commandes.md
/// §3.12.2, §6): 8 KiB.
const SEARCH_INITIAL_BYTES: usize = 8 * 1024;
/// The commands a large catalogue of the test adds to the real one.
const LARGE_CATALOGUE: usize = 2_000;

/// A host whose catalogue is that of a registry plus `LARGE_CATALOGUE` commands.
struct Large {
    inner: RegistryHost,
}

impl McpHost for Large {
    fn generation(&self) -> u64 {
        self.inner.generation()
    }

    fn catalog(&self) -> Vec<u8> {
        let mut catalogue: Value =
            serde_json::from_slice(&self.inner.catalog()).unwrap_or_default();
        if let Some(commands) = catalogue["commands"].as_array_mut() {
            for rank in 0..LARGE_CATALOGUE {
                commands.push(json!({
                    "name": format!("bulk.item_{rank:04}.set"),
                    "title": "bulk", "summary": "Set an item of the bulk.",
                    "details": "A command of a large catalogue, never listed in the mode search.",
                    "effect": "control", "undo": "none",
                    "input_schema": {"type": "object", "properties": {"value": {"type": "number"}}},
                    "result_schema": {"type": "object"},
                }));
            }
            commands.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        }
        serde_json::to_vec(&catalogue).unwrap_or_default()
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        self.inner.call(call)
    }
}

#[test]
fn mcp_search_mode_under_8k() -> Outcome {
    for served in BOTH {
        let settings = McpSettings::default();
        let inner = RegistryHost::new(
            registry(&["garden", "weather", "archive"], None)?,
            &settings,
        );
        // The budget holds with the texts a tool's catalogue carries.
        assert!(t3dd_command::texts_present());
        let server = McpServer::new(Box::new(Large { inner }), settings);
        let lines = session(
            served,
            server,
            &[
                request(1, "server/discover", json!({"_meta": meta_latest()})),
                request(2, "tools/list", json!({"_meta": meta_latest()})),
            ],
        )?;
        let bytes: usize = lines
            .iter()
            .flatten()
            .map(|line| line.to_string().len())
            .sum();
        assert!(bytes <= SEARCH_INITIAL_BYTES, "{served:?}: {bytes} bytes");
        let tools = answer_of(&lines[1])?["result"]["tools"]
            .as_array()
            .ok_or("tools")?
            .len();
        assert_eq!(tools, t3dd_mcp::DEFAULT_PINNED.len(), "{served:?}");
        // The pinned tools carry no schema of their result (amendment 26): the bulk of the
        // envelope, each time, would pass the budget.
        for tool in answer_of(&lines[1])?["result"]["tools"]
            .as_array()
            .ok_or("tools")?
        {
            assert!(tool.get("outputSchema").is_none(), "{served:?}: {tool}");
        }
    }
    Ok(())
}

#[test]
fn trace_context_reaches_the_call() -> Outcome {
    const PARENT: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
    for served in BOTH {
        let (server, host) = mcp_over(&[], McpSettings::default())?;
        session(
            served,
            server,
            &[request(
                1,
                "tools/call",
                json!({"name": "session.info", "arguments": {},
                "_meta": meta_with(json!({"traceparent": PARENT, "tracestate": "t3dd=1"}))}),
            )],
        )?;
        assert_eq!(
            host.held().last_trace.as_deref(),
            Some(PARENT),
            "{served:?}"
        );
    }
    Ok(())
}

/// A host whose one command starts a job.
struct Starts;

impl McpHost for Starts {
    fn generation(&self) -> u64 {
        1
    }

    fn catalog(&self) -> Vec<u8> {
        br#"{"commands": [{"name": "bake.run", "title": "bake.run", "effect": "control",
            "undo": "none", "input_schema": {"type": "object"}, "result_schema": {"type": "object"}}]}"#
            .to_vec()
    }

    fn call(&self, _call: &HostCall<'_>) -> Vec<u8> {
        br#"{"format": "t3dd.result.v1", "status": "pending", "result": null, "job": "3v1"}"#
            .to_vec()
    }
}

#[test]
fn progress_told_for_a_job() -> Outcome {
    for served in BOTH {
        let server = McpServer::new(Box::new(Starts), McpSettings::default());
        let lines = session(
            served,
            server,
            &[request(
                1,
                "tools/call",
                json!({"name": "bake.run", "arguments": {},
                "_meta": meta_with(json!({"progressToken": "p1"}))}),
            )],
        )?;
        let progress = lines[0]
            .iter()
            .find(|line| line["method"] == "notifications/progress")
            .ok_or("a notification of progress")?;
        assert_eq!(progress["params"]["progressToken"], "p1", "{served:?}");
        assert_eq!(progress["params"]["total"].as_f64(), Some(1000.0));
        assert_eq!(
            answer_of(&lines[0])?["result"]["structuredContent"]["job"],
            "3v1"
        );
    }
    Ok(())
}

#[test]
fn http_of_the_plan_b() -> Outcome {
    let (mut server, _host) = mcp_over(&[], McpSettings::default())?;
    let list = br#"{"jsonrpc": "2.0", "id": 1, "method": "tools/list"}"#;
    let exchange = |method, mcp_method, body| HttpExchange {
        method,
        mcp_method,
        mcp_name: None,
        body,
    };
    let answered = answer_http(&mut server, &exchange("POST", Some("tools/list"), list));
    assert_eq!(answered.status, 200);
    assert_eq!(answered.content_type, Some("application/json"));
    let page: Value = serde_json::from_slice(&answered.body)?;
    assert!(page["result"]["tools"].is_array());
    assert_eq!(
        answer_http(&mut server, &exchange("GET", None, b"")).status,
        405
    );
    assert_eq!(
        answer_http(&mut server, &exchange("POST", Some("tools/call"), list)).status,
        400
    );
    let notification = br#"{"jsonrpc": "2.0", "method": "notifications/initialized"}"#;
    assert_eq!(
        answer_http(&mut server, &exchange("POST", None, notification)).status,
        202
    );
    Ok(())
}

/// The modules of the third composition: each module drawn by a seed written here, the same
/// set at each run.
fn drawn_modules() -> Vec<&'static str> {
    const COMPOSITION_SEED: u64 = 0x7d3d_0004;
    (0_u64..)
        .zip(MODULES)
        .filter(|(rank, _)| t3dd_math::draw::word(COMPOSITION_SEED, 0, *rank) & 1 == 1)
        .map(|(_, (module, _))| module)
        .collect()
}

/// The page size of the parity: small, so that the walk crosses several cursors.
const PARITY_PAGE: u32 = 7;

#[test]
#[ignore = "run by the command-parity step"]
fn parity_mcp_schemas() -> Outcome {
    let drawn = drawn_modules();
    assert!(
        !drawn.is_empty() && drawn.len() < MODULES.len(),
        "the seed draws a part of the modules: {drawn:?}"
    );
    let compositions: [&[&str]; 3] = [&["garden", "weather", "archive"], &[], &drawn];
    for present in compositions {
        let registry = registry(present, None)?;
        let catalogue: Value = serde_json::from_slice(&registry.catalog().full)?;
        let commands = catalogue["commands"].as_array().ok_or("commands")?;
        let mut lists = Vec::new();
        for served in BOTH {
            let (server, _host) = mcp_over(present, all_by(PARITY_PAGE)?)?;
            let tools = every_tool(served, server)?;
            assert_eq!(tools.len(), commands.len(), "{served:?} {present:?}");
            for (tool, command) in tools.iter().zip(commands) {
                let name = command["name"].as_str().unwrap_or_default();
                assert_eq!(tool["name"], command["name"], "{served:?}");
                assert_eq!(tool["inputSchema"], command["input_schema"], "{name}");
                assert_eq!(
                    tool["outputSchema"],
                    envelope_schema(command["result_schema"].clone()),
                    "{name}"
                );
                let effect = command["effect"].as_str().unwrap_or_default();
                let hints = &tool["annotations"];
                assert_eq!(hints["readOnlyHint"], effect == "observe", "{name}");
                assert_eq!(hints["openWorldHint"], effect == "external", "{name}");
                if effect == "destroy" {
                    assert_eq!(hints["destructiveHint"], true, "{name}");
                }
                for hint in [
                    "readOnlyHint",
                    "destructiveHint",
                    "idempotentHint",
                    "openWorldHint",
                ] {
                    assert!(hints[hint].is_boolean(), "{name}: {hint} set explicitly");
                }
                assert!(
                    tool["description"]
                        .as_str()
                        .is_some_and(|text| text.contains(effect)),
                    "{name}"
                );
            }
            for (module, set) in MODULES {
                for decl in set.commands {
                    let listed = tools.iter().any(|tool| tool["name"] == decl.name);
                    assert_eq!(listed, present.contains(&module), "{}", decl.name);
                }
            }
            // Each domain of an absent module answers that the module is absent.
            let absent: Vec<&str> = MODULES
                .iter()
                .filter(|(module, _)| !present.contains(module))
                .flat_map(|(_, set)| set.commands.iter().map(|decl| decl.name))
                .collect();
            let (server, _host) = mcp_over(present, all_by(PARITY_PAGE)?)?;
            let calls: Vec<Value> = (1_u64..)
                .zip(&absent)
                .map(|(id, name)| call_latest(id, name, json!({})))
                .collect();
            let lines = session(served, server, &calls)?;
            for (name, lines) in absent.iter().zip(&lines) {
                let error = &answer_of(lines)?["error"];
                assert_eq!(error["code"], -32602, "{served:?} {name}");
                assert_eq!(
                    error["data"]["error"]["code"],
                    "command.module_absent",
                    "{served:?} {name}: domain {}",
                    domain_of(name)
                );
            }
            lists.push(tools);
        }
        assert_eq!(lists[0], lists[1], "both servers list the same tools");
    }
    Ok(())
}

#[test]
fn structured_content_conforms_even_failed() -> Outcome {
    let (server, _host) = mcp_over(&["garden"], all_by(1_000)?)?;
    let registry = registry(&["garden"], None)?;
    let catalogue: Value = serde_json::from_slice(&registry.catalog().full)?;
    let schema_of = |name: &str| {
        catalogue["commands"]
            .as_array()
            .and_then(|commands| commands.iter().find(|command| command["name"] == name))
            .map(|command| envelope_schema(command["result_schema"].clone()))
    };
    let lines = session(
        Served::PlanB,
        server,
        &[
            call(1, "garden.plant.list", json!({})),
            call(2, "garden.plant.move", json!({"meters": 1e9})),
        ],
    )?;
    for (lines, name) in lines.iter().zip(["garden.plant.list", "garden.plant.move"]) {
        let schema = schema_of(name).ok_or("a schema")?;
        let validator = jsonschema::validator_for(&schema).map_err(|error| error.to_string())?;
        let structured = &answer_of(lines)?["result"]["structuredContent"];
        let faults: Vec<String> = validator
            .iter_errors(structured)
            .map(|error| format!("{error} at {}", error.instance_path()))
            .collect();
        assert!(faults.is_empty(), "{name}: {faults:#?}\n{structured}");
    }
    Ok(())
}

#[test]
fn elicitation_shows_plan_and_token_without_confirming() -> Outcome {
    for served in BOTH {
        let (server, host) = mcp_over(&["garden"], McpSettings::default())?;
        let elicits = meta_with(json!({"io.modelcontextprotocol/clientCapabilities":
                                       {"elicitation": {}}}));
        let first = request(
            1,
            "tools/call",
            json!({"name": "garden.plant.move", "arguments": {"plant": "rose", "meters": 1.0},
                   "_meta": elicits}),
        );
        let lines = session(served, server, &[first])?;
        let asked = &answer_of(&lines[0])?["result"];
        assert_eq!(asked["resultType"], "input_required", "{served:?}: {asked}");
        let question = &asked["inputRequests"]["confirmation"];
        assert_eq!(question["method"], "elicitation/create", "{served:?}");
        let state = asked["requestState"].as_str().ok_or("a requestState")?;
        let refused: Value = serde_json::from_str(state)?;
        let token = refused["error"]["details"]["token"]
            .as_str()
            .ok_or("a token")?;
        let message = question["params"]["message"].as_str().ok_or("a message")?;
        assert!(message.contains(token), "{message}");
        assert!(message.contains("t3dd confirm"), "{message}");
        // The client answers the person's acceptance and echoes the state: the answer is the
        // refusal that waits for a person, the same token; nothing was confirmed, nothing
        // parked a second time.
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        let lines = session(
            served,
            server,
            &[
                request(
                    2,
                    "tools/call",
                    json!({"name": "garden.plant.move",
                           "arguments": {"plant": "rose", "meters": 1.0},
                           "inputResponses": {"confirmation": {"action": "accept", "content": {}}},
                           "requestState": state, "_meta": meta_latest()}),
                ),
                call_latest(3, "confirmation.list", json!({})),
            ],
        )?;
        let again = answer_of(&lines[0])?;
        assert_eq!(
            code_of(again),
            "command.needs_confirmation",
            "{served:?}: {again}"
        );
        assert_eq!(
            again["result"]["structuredContent"]["error"]["details"]["token"], token,
            "{served:?}"
        );
        let waiting = &answer_of(&lines[1])?["result"]["structuredContent"]["result"];
        assert_eq!(
            waiting["confirmations"].as_array().map(Vec::len),
            Some(1),
            "{served:?}: {waiting}"
        );
    }
    Ok(())
}

/// What a host of test that starts jobs and holds waits saw and holds.
#[derive(Default)]
struct Held {
    released: bool,
    cancels: Vec<String>,
}

/// A host whose `bake.run` starts a job, whose `job.wait` holds until `release.now` (or a
/// time out), and which records each `job.cancel`.
#[derive(Clone, Default)]
struct Jobs(Arc<(Mutex<Held>, Condvar)>);

/// How long a held `job.wait` of the tests waits for its release before it answers anyway.
const HELD_WAIT: Duration = Duration::from_secs(5);

impl Jobs {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl McpHost for Jobs {
    fn generation(&self) -> u64 {
        1
    }

    fn catalog(&self) -> Vec<u8> {
        let command = |name: &str| {
            json!({"name": name, "title": name, "effect": "observe", "undo": "none",
                   "input_schema": {"type": "object"}, "result_schema": {"type": "object"}})
        };
        json!({"commands": [command("bake.run"), command("job.cancel"), command("job.wait"),
                            command("release.now")]})
        .to_string()
        .into_bytes()
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        let done = |result: Value| {
            json!({"format": "t3dd.result.v1", "status": "done", "result": result})
                .to_string()
                .into_bytes()
        };
        match call.name {
            "bake.run" => json!({"format": "t3dd.result.v1", "status": "pending",
                                 "result": null, "job": format!("{}v1", call.args.len())})
            .to_string()
            .into_bytes(),
            "job.cancel" => {
                self.held().cancels.push(call.args.to_owned());
                done(json!({"stopped": true}))
            }
            "release.now" => {
                self.held().released = true;
                self.0.1.notify_all();
                done(json!({}))
            }
            _ => {
                let held = self.held();
                let (held, _) = self
                    .0
                    .1
                    .wait_timeout_while(held, HELD_WAIT, |held| !held.released)
                    .unwrap_or_else(PoisonError::into_inner);
                done(json!({"released": held.released}))
            }
        }
    }
}

/// How many times, and how far apart, a test looks for a cancel served beside the requests.
const CANCEL_TRIES: u32 = 200;
const CANCEL_PAUSE: Duration = Duration::from_millis(10);

#[test]
fn cancelled_call_cancels_its_job() -> Outcome {
    for served in BOTH {
        let host = Jobs::default();
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        session(
            served,
            server,
            &[
                call_latest(1, "bake.run", json!({})),
                json!({"jsonrpc": "2.0", "method": "notifications/cancelled",
                       "params": {"requestId": 1}}),
                call_latest(2, "release.now", json!({})),
            ],
        )?;
        // `rmcp` serves a notification beside the requests: its cancel lands within a while.
        for _ in 0..CANCEL_TRIES {
            if !host.held().cancels.is_empty() {
                break;
            }
            std::thread::sleep(CANCEL_PAUSE);
        }
        assert_eq!(host.held().cancels, [r#"{"id":"2v1"}"#], "{served:?}");
    }
    Ok(())
}

#[test]
fn followed_jobs_are_bounded() -> Outcome {
    let host = Jobs::default();
    let mut server = McpServer::new(
        Box::new(host.clone()),
        McpSettings::default().with_followed_jobs(2)?,
    );
    let mut input = Vec::new();
    for id in 1..=3 {
        input.extend(format!("{}\n", call_latest(id, "bake.run", json!({}))).into_bytes());
    }
    for id in [1, 3] {
        input.extend(
            format!(
                "{}\n",
                json!({"jsonrpc": "2.0", "method": "notifications/cancelled",
                                    "params": {"requestId": id}})
            )
            .into_bytes(),
        );
    }
    let mut output = Vec::new();
    serve_lines(&mut server, &mut input.as_slice(), &mut output)?;
    // The first job was forgotten for the third, never cancelled: only the third is.
    assert_eq!(server.forgotten_jobs(), 1);
    assert_eq!(host.held().cancels.len(), 1);
    Ok(())
}

#[test]
fn another_request_served_during_a_job_wait() -> Outcome {
    for served in BOTH {
        let host = Jobs::default();
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        let answers = session_unwaited(
            served,
            server,
            &[
                call_latest(1, "job.wait", json!({"id": "1v1", "wait_ms": 60_000})),
                call_latest(2, "release.now", json!({})),
            ],
        )?;
        let ids: Vec<&Value> = answers.iter().map(|answer| &answer["id"]).collect();
        assert_eq!(ids, [&json!(2), &json!(1)], "{served:?}: {answers:?}");
        assert_eq!(
            answers[1]["result"]["structuredContent"]["result"]["released"], true,
            "{served:?}"
        );
    }
    Ok(())
}
