//! The MCP surface over real registries, on both servers (`rmcp` and the plan B), through
//! standard input and output as `t3dd mcp` serves it (docs/design/commandes.md §3.12.2, §12,
//! amendments 26 to 28). Every test runs on both servers, but those that read the inside of
//! the plan B (its counters) or its HTTP.
//!
//! - `parity_mcp_schemas` (C-8, run by the command-parity step): for three compositions of
//!   modules, each command present is a tool with the schemas of the catalogue and its hints,
//!   no command of an absent module is one, and every name of its domain answers
//!   `command.module_absent`.

mod common;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
#[cfg(feature = "rmcp")]
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use common::{
    ChannelOutput, FACT_WAIT, LONG_WAIT_MS, Outcome, PlanBThread, RegistryHost, Served, Step,
    answer_of, answer_to, approve_every_waiting, asleep_at_rest, bytes_then_closed, cancel,
    catalogue_of, done, every_tool, input_of, least_unsigned, lines_of, list_page, meta_latest,
    plan_b_exchange, request, session, session_unwaited, steps, unsigned_bounds, until,
    written_bytes, written_then_closed,
};
#[cfg(feature = "rmcp")]
use common::{PIPE, line_of, on_rmcp};
use serde_json::{Value, json};
use t3dd_command::test_support::surface_modules::{
    MODULES, PLANT_NAME, compositions, every, registry,
};
use t3dd_command::{AuthorKind, CallOrigin, CallSource, envelope_schema, grammar::domain_of};
use t3dd_mcp::{
    Exposure, GateHost, HostCall, HttpCall, HttpCalled, HttpExchange, HttpReply, HttpStep, McpHost,
    McpServer, McpSettings, StdThreads, TextMirror, TraceContext, UNTRUSTED_CLOSE, UNTRUSTED_OPEN,
    answer_http, finish_http, serve_lines,
};
use t3dd_settings::SettingRef;

// The servers a test drives: both, with the option `rmcp`; the plan B alone without it.
#[cfg(feature = "rmcp")]
const BOTH: [Served; 2] = [Served::PlanB, Served::Rmcp];
#[cfg(not(feature = "rmcp"))]
const BOTH: [Served; 1] = [Served::PlanB];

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

/// A call of the tool `name` with `arguments` and the `_meta` `meta`.
fn call_with_meta(id: u64, name: &str, arguments: Value, meta: Value) -> Value {
    request(
        id,
        "tools/call",
        json!({"name": name, "arguments": arguments, "_meta": meta}),
    )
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
    call_with_meta(id, name, arguments, meta_latest())
}

/// The object `object` with the members of `more`.
fn extended(mut object: Value, more: Value) -> Value {
    if let (Some(members), Value::Object(more)) = (object.as_object_mut(), more) {
        members.extend(more);
    }
    object
}

/// The `_meta` of the revision `2026-07-28`, with `more`.
fn meta_with(more: Value) -> Value {
    extended(meta_latest(), more)
}

/// The code of the error of the envelope of a result.
fn code_of(answer: &Value) -> &Value {
    &answer["result"]["structuredContent"]["error"]["code"]
}

/// The tools of the answer of a list.
fn tools_of(answer: &Value) -> Result<&Vec<Value>, Box<dyn std::error::Error>> {
    Ok(answer["result"]["tools"].as_array().ok_or("tools")?)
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
        let listed = &answer_of(&lines[2])?["result"];
        assert!(listed.get("resultType").is_none(), "{served:?}: {listed}");
        let names: Vec<&Value> = tools_of(answer_of(&lines[2])?)?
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
    // Both servers, with the option `rmcp`.
    #[cfg(feature = "rmcp")]
    assert_eq!(
        seen[0], seen[1],
        "both servers give the same list and results"
    );
    Ok(())
}

#[test]
fn plan_b_refuses_what_is_not_a_request() -> Outcome {
    let (mut server, _host) = mcp_over(&[], McpSettings::default())?;
    let input: &[u8] = b"{not json\n{\"jsonrpc\":\"2.0\",\"id\":1}\n\
        {\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"prompts/list\"}\n\
        {\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/list\",\"params\":{\"cursor\":\"0-9\"}}\n\
        {\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/list\",\"params\":{\"_meta\":\
        {\"io.modelcontextprotocol/protocolVersion\":\"2099-01-01\"}}}\n";
    let mut output = Vec::new();
    serve_lines(&mut server, Box::new(input), &mut output)?;
    let codes: Vec<Value> = lines_of(&output)?
        .iter()
        .map(|line| line["error"]["code"].clone())
        .collect();
    assert_eq!(codes, [-32700, -32600, -32601, -32602, -32022]);
    Ok(())
}

#[test]
fn a_message_too_long_is_refused_and_the_server_goes_on() -> Outcome {
    let least = least_unsigned(McpSettings::MAX_MESSAGE_BYTES)?;
    let settings = McpSettings::default().with_max_message_bytes(least)?;
    let padding = "x".repeat(usize::try_from(least)?);
    for served in BOTH {
        let (server, _host) = mcp_over(&[], settings.clone())?;
        let answers = session_unwaited(
            served,
            server,
            &[
                request(1, "ping", json!({"padding": padding})),
                call_latest(2, "session.info", json!({})),
            ],
        )?;
        assert_eq!(answers.len(), 2, "{served:?}");
        let refused = answers
            .iter()
            .find(|answer| answer["id"].is_null())
            .ok_or("a refusal")?;
        assert_eq!(refused["error"]["code"], -32600, "{served:?}: {refused}");
        let served_after = answers
            .iter()
            .find(|answer| answer["id"] == 2)
            .ok_or("the call after")?;
        assert_eq!(served_after["result"]["isError"], false, "{served:?}");
    }
    Ok(())
}

#[test]
fn mcp_default_is_read_only() -> Outcome {
    for served in BOTH {
        let (server, _host) = mcp_over(&["garden", "archive"], McpSettings::default())?;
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
                call_latest(3, "archive.save", json!({})),
                call_latest(4, "garden.plant.list", json!({})),
                call_latest(5, "confirmation.list", json!({})),
            ],
        )?;
        for rank in [0, 1, 2] {
            let answer = answer_of(&lines[rank])?;
            assert_eq!(
                code_of(answer),
                "command.needs_confirmation",
                "{served:?}: {answer}"
            );
            assert_eq!(answer["result"]["isError"], true);
        }
        let read = answer_of(&lines[3])?;
        assert_eq!(
            read["result"]["structuredContent"]["status"], "done",
            "{served:?}"
        );
        // The three changes wait for a person: none was applied.
        let waiting = &answer_of(&lines[4])?["result"]["structuredContent"]["result"];
        assert_eq!(
            waiting["confirmations"].as_array().map(Vec::len),
            Some(3),
            "{served:?}: {waiting}"
        );
    }
    Ok(())
}

/// An agent of the default grants (`observe` alone) subscribes to a topic by `tools/call`, as to
/// any command, without a person: the subscription is its connection's, and the topic keeps its
/// events for it (docs/design/commandes.md §3.7.3, amendments 36 point 1 and 79). Fault posed:
/// `event.subscribe` of the class `control` → the call waits for a person, and the topic keeps
/// nothing.
#[test]
fn an_agent_of_observe_subscribes_by_tools_call() -> Outcome {
    for served in BOTH {
        let (server, _host) = mcp_over(&[], McpSettings::default())?;
        let lines = session(
            served,
            server,
            &[
                call_latest(1, "event.subscribe", json!({"topics": ["job.finished"]})),
                call_latest(2, "event.list_topics", json!({})),
            ],
        )?;
        let subscribed = answer_of(&lines[0])?;
        assert_eq!(
            subscribed["result"]["structuredContent"]["status"], "done",
            "{served:?}: {subscribed}"
        );
        let topics = &answer_of(&lines[1])?["result"]["structuredContent"]["result"]["topics"];
        let finished = topics
            .as_array()
            .and_then(|topics| topics.iter().find(|topic| topic["name"] == "job.finished"))
            .ok_or("the topic job.finished")?;
        assert_eq!(finished["subscribers"], 1, "{served:?}: {finished}");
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

/// Freezes a new catalogue in `host`: the foundation and `present`.
fn reload_registry(host: &RegistryHost, present: &[&str]) -> Result<(), String> {
    let mut held = host.held();
    held.registry = registry(present, Some(&held.registry)).map_err(|error| error.to_string())?;
    Ok(())
}

/// The work of a step that freezes a new catalogue in `host`: the foundation and `present`.
fn reload(host: &RegistryHost, present: &'static [&'static str]) -> Step {
    let host = host.clone();
    Step::Do(Box::new(move || reload_registry(&host, present)))
}

#[test]
fn new_tool_needs_approval() -> Outcome {
    for served in BOTH {
        let (server, host) = mcp_over(&[], all_by(1_000)?)?;
        let approving = host.clone();
        let lines = steps(
            served,
            server,
            vec![
                Step::Send(call_latest(1, "session.info", json!({}))),
                reload(&host, &["weather"]),
                // At 2025-11-25, a changed list is told on the connection.
                Step::Send(request(2, "tools/list", json!({}))),
                Step::Send(call_latest(3, "weather.cloud.list", json!({}))),
                // A person approves the new tool at the interface.
                Step::Do(Box::new(move || {
                    match approve_every_waiting(&approving.held().registry) {
                        Ok(1) => Ok(()),
                        Ok(approved) => Err(format!("{approved} confirmations approved, not 1")),
                        Err(error) => Err(error.to_string()),
                    }
                })),
                Step::Send(call_latest(4, "weather.cloud.list", json!({}))),
            ],
        )?;
        assert_eq!(
            answer_of(&lines[0])?["result"]["isError"],
            false,
            "{served:?}"
        );
        assert!(
            told_changed(&lines[2]),
            "{served:?}: the client is told before its list: {:?}",
            lines[2]
        );
        assert!(
            tools_of(answer_of(&lines[2])?)?
                .iter()
                .any(|tool| tool["name"] == "weather.cloud.list")
        );
        let refused = answer_of(&lines[3])?;
        assert_eq!(
            code_of(refused),
            "command.needs_confirmation",
            "{served:?}: {refused}"
        );
        let called = answer_of(&lines[5])?;
        assert_eq!(
            called["result"]["structuredContent"]["status"], "done",
            "{served:?}: {called}"
        );
    }
    Ok(())
}

#[test]
fn a_refused_request_still_tells_the_list_change() -> Outcome {
    for served in BOTH {
        let (server, host) = mcp_over(&[], all_by(1_000)?)?;
        let unknown_revision = json!({"_meta": {"io.modelcontextprotocol/protocolVersion":
                                                "1999-01-01"}});
        let lines = steps(
            served,
            server,
            vec![
                Step::Send(request(1, "tools/list", json!({}))),
                reload(&host, &["weather"]),
                // Refused for its revision: the change it took is told all the same.
                Step::Send(request(2, "tools/list", unknown_revision)),
            ],
        )?;
        assert!(
            answer_of(&lines[2])?.get("error").is_some(),
            "{served:?}: {:?}",
            lines[2]
        );
        assert!(told_changed(&lines[2]), "{served:?}: {:?}", lines[2]);
    }
    Ok(())
}

#[test]
fn a_changed_list_is_told_even_when_the_call_fails() -> Outcome {
    for served in BOTH {
        let (server, host) = mcp_over(&[], all_by(1_000)?)?;
        let lines = steps(
            served,
            server,
            vec![
                Step::Send(request(1, "tools/list", json!({"_meta": meta_latest()}))),
                // At 2026-07-28, a changed list is told on a stream that asked it, alone.
                Step::Post(listen(json!(5), &[], json!({"toolsListChanged": true}))),
                Step::Await(1),
                // The stream settled: nothing waits to be told.
                Step::Send(request(7, "ping", json!({}))),
                reload(&host, &["weather"]),
                // A `requestState` this server never gave: refused by the server itself.
                Step::Send(request(
                    2,
                    "tools/call",
                    json!({"name": "session.info", "arguments": {}, "requestState": "forged",
                           "_meta": meta_latest()}),
                )),
                Step::Send(request(6, "ping", json!({}))),
            ],
        )?;
        assert_eq!(answer_of(&lines[5])?["error"]["code"], -32602, "{served:?}");
        // Told as the call that fails is served: before the answer of the request after it.
        let told = notices(&lines[..=6], "notifications/tools/list_changed");
        assert_eq!(told.len(), 1, "{served:?}: {lines:?}");
        assert_eq!(
            stream_of(told[0]),
            5,
            "{served:?}: never out of a stream: {told:?}"
        );
    }
    Ok(())
}

#[test]
fn mcp_list_pages_prebuilt() -> Outcome {
    // The counter of the pages built, read on the plan B.
    let (mut server, host) = mcp_over(&["garden", "archive"], all_by(3)?)?;
    let list = request(1, "tools/list", json!({}));
    let first = plan_b_exchange(&mut server, &list)?;
    assert_eq!(server.page_builds(), 1);
    let second = plan_b_exchange(&mut server, &list)?;
    assert_eq!(server.page_builds(), 1, "a list serializes nothing");
    assert_eq!(first, second);
    {
        let mut held = host.held();
        let reloaded = registry(&["garden"], Some(&held.registry))?;
        held.registry = reloaded;
    }
    plan_b_exchange(&mut server, &list)?;
    assert_eq!(server.page_builds(), 2, "a new catalogue makes new pages");
    // On both servers: the same page twice, then a page of the new catalogue only.
    for served in BOTH {
        let (server, host) = mcp_over(&["garden", "archive"], all_by(1_000)?)?;
        let lines = steps(
            served,
            server,
            vec![
                Step::Send(request(1, "tools/list", json!({}))),
                Step::Send(request(1, "tools/list", json!({}))),
                reload(&host, &["garden"]),
                Step::Send(request(1, "tools/list", json!({}))),
            ],
        )?;
        assert_eq!(answer_of(&lines[0])?, answer_of(&lines[1])?, "{served:?}");
        let third = tools_of(answer_of(&lines[3])?)?;
        assert!(
            third.iter().all(|tool| !tool["name"]
                .as_str()
                .unwrap_or_default()
                .starts_with("archive.")),
            "{served:?}"
        );
        assert!(third.iter().any(|tool| tool["name"] == "garden.plant.list"));
    }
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

    #[expect(
        clippy::expect_used,
        reason = "a host of test: a catalogue of another shape must fail the test, not shrink it"
    )]
    fn catalog(&self) -> Vec<u8> {
        let mut catalogue: Value =
            serde_json::from_slice(&self.inner.catalog()).expect("the catalogue is JSON");
        let commands = catalogue["commands"]
            .as_array_mut()
            .expect("the catalogue lists its commands");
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
        assert!(commands.len() > LARGE_CATALOGUE);
        serde_json::to_vec(&catalogue).expect("the catalogue writes")
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        self.inner.call(call)
    }
}

#[test]
fn mcp_search_mode_under_8k() -> Outcome {
    // The budget holds with the texts a tool's catalogue carries.
    assert!(t3dd_command::texts_present());
    let exchanges = [
        // A client of `2026-07-28`: the discovery, then the list.
        vec![
            request(1, "server/discover", json!({"_meta": meta_latest()})),
            request(2, "tools/list", json!({"_meta": meta_latest()})),
        ],
        // A client of `2025-11-25`: the handshake, then the list.
        vec![
            request(
                1,
                "initialize",
                json!({"protocolVersion": "2025-11-25",
                "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}),
            ),
            request(2, "tools/list", json!({})),
        ],
    ];
    for served in BOTH {
        for exchange in &exchanges {
            let large = |settings: &McpSettings| -> Result<McpServer, Box<dyn std::error::Error>> {
                let inner = RegistryHost::new(registry(every(), None)?, settings);
                Ok(McpServer::new(Box::new(Large { inner }), settings.clone()))
            };
            let settings = McpSettings::default();
            let written = written_bytes(served, large(&settings)?, exchange)?;
            let (bytes, lines) = (written.bytes, written.lines);
            assert!(bytes <= SEARCH_INITIAL_BYTES, "{served:?}: {bytes} bytes");
            let tools = tools_of(answer_of(&lines[1])?)?;
            assert_eq!(tools.len(), settings.pinned().count(), "{served:?}");
            // The pinned tools carry no schema of their result (amendment 26).
            for tool in tools {
                assert!(tool.get("outputSchema").is_none(), "{served:?}: {tool}");
            }
        }
    }
    Ok(())
}

#[test]
fn the_mode_domains_lists_its_domains_and_the_pinned() -> Outcome {
    let settings = McpSettings::default()
        .with_exposure(Exposure::Domains)
        .with_domains(&["weather".to_owned()])?;
    for served in BOTH {
        let (server, _host) = mcp_over(&["garden", "weather"], settings.clone())?;
        let lines = session(served, server, &[request(1, "tools/list", json!({}))])?;
        let names: Vec<&str> = tools_of(answer_of(&lines[0])?)?
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(
            names.contains(&"weather.cloud.list"),
            "{served:?}: {names:?}"
        );
        assert!(names.contains(&"session.info"), "{served:?}: {names:?}");
        assert!(
            names.iter().all(|name| !name.starts_with("garden.")),
            "{served:?}: {names:?}"
        );
    }
    Ok(())
}

#[test]
fn a_list_stays_fresh_for_mcp_list_ttl_ms() -> Outcome {
    let default = McpSettings::default().list_ttl_ms();
    for ttl in [default, default / 2] {
        let settings = McpSettings::default().with_list_ttl_ms(ttl)?;
        for served in BOTH {
            let (server, _host) = mcp_over(&[], settings.clone())?;
            let lines = session(
                served,
                server,
                &[
                    request(1, "tools/list", json!({"_meta": meta_latest()})),
                    request(2, "tools/list", json!({})),
                ],
            )?;
            let answer = answer_of(&lines[0])?;
            assert_eq!(
                answer["result"]["ttlMs"].as_u64(),
                Some(ttl),
                "{served:?}: {answer}"
            );
            // At 2025-11-25, a result goes without its hints of cache (amendment 32 point 18
            // (e)).
            let older = &answer_of(&lines[1])?["result"];
            for key in CACHE_HINTS {
                assert!(older.get(key).is_none(), "{served:?}: {key}: {older}");
            }
            assert_eq!(older["tools"], answer["result"]["tools"], "{served:?}");
        }
    }
    Ok(())
}

#[test]
fn the_mode_search_lists_mcp_pinned_and_its_meta_tools() -> Outcome {
    // The three meta-tools are listed even when `mcp.pinned` does not name them, each once.
    let meta = ["command.call", "command.describe", "command.search"];
    for pinned in [
        vec!["job.wait"],
        vec!["job.wait", "session.info", "command.call"],
    ] {
        let names: Vec<String> = pinned.iter().map(|name| (*name).to_owned()).collect();
        let settings = McpSettings::default().with_pinned(&names)?;
        let mut expected: Vec<&str> = pinned.iter().chain(&meta).copied().collect();
        expected.sort_unstable();
        expected.dedup();
        for served in BOTH {
            let (server, _host) = mcp_over(&["garden"], settings.clone())?;
            let lines = session(served, server, &[request(1, "tools/list", json!({}))])?;
            let mut listed: Vec<&str> = tools_of(answer_of(&lines[0])?)?
                .iter()
                .filter_map(|tool| tool["name"].as_str())
                .collect();
            listed.sort_unstable();
            assert_eq!(listed, expected, "{served:?}: {pinned:?}");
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
            &[call_with_meta(
                1,
                "session.info",
                json!({}),
                meta_with(json!({"traceparent": PARENT, "tracestate": "t3dd=1"})),
            )],
        )?;
        assert_eq!(
            host.held().last_trace,
            TraceContext::parse(PARENT, Some("t3dd=1")),
            "{served:?}"
        );
        assert_eq!(
            host.held()
                .last_trace
                .as_ref()
                .and_then(TraceContext::tracestate),
            Some("t3dd=1")
        );
        // A malformed one never reaches the host.
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        session(
            served,
            server,
            &[call_with_meta(
                2,
                "session.info",
                json!({}),
                meta_with(json!({"traceparent": "00-zz"})),
            )],
        )?;
        assert_eq!(host.held().last_trace, None, "{served:?}");
    }
    Ok(())
}

#[test]
fn progress_told_for_a_job_before_its_answer() -> Outcome {
    for served in BOTH {
        let server = McpServer::new(Box::new(Jobs::default()), McpSettings::default());
        let lines = session(
            served,
            server,
            &[
                call_with_meta(
                    1,
                    "bake.run",
                    json!({}),
                    meta_with(json!({"progressToken": "p1"})),
                ),
                call_latest(2, "bake.run", json!({})),
            ],
        )?;
        let methods: Vec<&Value> = lines[0].iter().map(|line| &line["method"]).collect();
        assert_eq!(
            methods[0], "notifications/progress",
            "{served:?}: {:?}",
            lines[0]
        );
        let progress = &lines[0][0];
        assert_eq!(progress["params"]["progressToken"], "p1", "{served:?}");
        assert_eq!(progress["params"]["total"].as_f64(), Some(1000.0));
        assert_eq!(
            answer_to(&lines[0], &json!(1))?["result"]["structuredContent"]["job"],
            "1v1"
        );
        // Without a token, no progress is told.
        assert!(
            lines[1]
                .iter()
                .all(|line| line["method"] != "notifications/progress"),
            "{served:?}: {:?}",
            lines[1]
        );
    }
    Ok(())
}

/// The reply of HTTP that `step` comes to, each call served without the server, then finished.
fn answered_http(mut step: HttpStep, server: &mut McpServer) -> HttpReply {
    loop {
        match step {
            HttpStep::Answered(reply) => return reply,
            HttpStep::Call(call) => step = finish_http(server, call.call_host()),
        }
    }
}

/// An exchange of HTTP of `method`, its header `Mcp-Method` and its `body`.
fn exchange<'a>(method: &'a str, mcp_method: Option<&'a str>, body: &'a [u8]) -> HttpExchange<'a> {
    HttpExchange {
        method,
        mcp_method,
        mcp_name: None,
        body,
    }
}

/// A `POST` of `body` to the server of HTTP.
fn post(body: &[u8]) -> HttpExchange<'_> {
    exchange("POST", None, body)
}

/// The host called for `call` on a thread of its own, as the server of HTTP does.
fn call_in_thread(call: HttpCall) -> std::sync::mpsc::Receiver<HttpCalled> {
    let (done, called) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _gone = done.send(call.call_host());
    });
    called
}

/// What the host answered on its thread, waited for at most `bound`: a call that never ends
/// (a place that leaked) fails the test instead of holding it.
fn called_within(
    called: &std::sync::mpsc::Receiver<HttpCalled>,
    bound: Duration,
) -> Result<HttpCalled, Box<dyn std::error::Error>> {
    Ok(called
        .recv_timeout(bound)
        .map_err(|_| "the call did not end in time")?)
}

#[test]
fn http_of_the_plan_b() -> Outcome {
    let (mut server, _host) = mcp_over(&[], McpSettings::default())?;
    let list = br#"{"jsonrpc": "2.0", "id": 1, "method": "tools/list"}"#;
    let step = answer_http(&mut server, &exchange("POST", Some("tools/list"), list));
    let reply = answered_http(step, &mut server);
    assert_eq!(reply.status, 200);
    assert_eq!(reply.content_type, Some("application/json"));
    let page: Value = serde_json::from_slice(&reply.body)?;
    assert!(page["result"]["tools"].is_array());
    // A call: prepared, the host called without the server, finished.
    let info = br#"{"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                    "params": {"name": "session.info", "arguments": {}}}"#;
    let HttpStep::Call(call) = answer_http(&mut server, &exchange("POST", None, info)) else {
        return Err("a call to serve without the server".into());
    };
    let reply = answered_http(finish_http(&mut server, call.call_host()), &mut server);
    let answer: Value = serde_json::from_slice(&reply.body)?;
    assert_eq!(answer["id"], 2);
    assert_eq!(answer["result"]["structuredContent"]["status"], "done");
    let step = answer_http(&mut server, &exchange("GET", None, b""));
    assert_eq!(answered_http(step, &mut server).status, 405);
    let step = answer_http(&mut server, &exchange("POST", Some("tools/call"), list));
    assert_eq!(answered_http(step, &mut server).status, 400);
    let notification = br#"{"jsonrpc": "2.0", "method": "notifications/initialized"}"#;
    let step = answer_http(&mut server, &exchange("POST", None, notification));
    assert_eq!(answered_http(step, &mut server).status, 202);
    // A body longer than `mcp.max_message_bytes` is refused unread.
    let least = least_unsigned(McpSettings::MAX_MESSAGE_BYTES)?;
    let mut small = McpServer::new(
        Box::new(Jobs::default()),
        McpSettings::default().with_max_message_bytes(least)?,
    );
    let long = vec![b' '; usize::try_from(least)? + 1];
    let step = answer_http(&mut small, &exchange("POST", None, &long));
    let reply = answered_http(step, &mut small);
    assert_eq!(reply.status, 400);
    let refused: Value = serde_json::from_slice(&reply.body)?;
    assert_eq!(refused["error"]["code"], -32600);
    Ok(())
}

/// The seed that draws the third composition of modules of the parity, the same set at each run.
const COMPOSITION_SEED: u64 = 0x7d3d_0004;

/// The page size of the parity: small, so that the walk crosses several cursors.
const PARITY_PAGE: u32 = 7;

#[test]
#[ignore = "run by the command-parity step"]
fn parity_mcp_schemas() -> Outcome {
    for present in &compositions(COMPOSITION_SEED)? {
        let registry = registry(present, None)?;
        let catalogue: Value = serde_json::from_slice(&registry.catalog().full)?;
        let commands = catalogue["commands"].as_array().ok_or("commands")?;
        let max_pages = u64::try_from(commands.len())? / u64::from(PARITY_PAGE) + 1;
        let mut lists = Vec::new();
        for served in BOTH {
            let (server, _host) = mcp_over(present, all_by(PARITY_PAGE)?)?;
            let tools = every_tool(served, server, max_pages)?;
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
                assert!(!effect.is_empty(), "{name}: a class of effect");
                // The hints are those of the catalogue, every one set, and the title.
                let mut hints = tool["annotations"].clone();
                assert_eq!(hints["title"], command["title"], "{name}");
                if let Some(hints) = hints.as_object_mut() {
                    hints.remove("title");
                }
                assert_eq!(hints, command["hints"], "{name}");
                for hint in [
                    "readOnlyHint",
                    "destructiveHint",
                    "idempotentHint",
                    "openWorldHint",
                ] {
                    assert!(hints[hint].is_boolean(), "{name}: {hint}");
                }
                // Read only is an observation (one that keeps no state of its connection, which
                // the catalogue's own hints say: `commandes.md` amendment 79 point 1); an
                // observation is never destructive (amendment 43, points 62 and 69 (b)).
                if hints["readOnlyHint"] == true {
                    assert_eq!(effect, "observe", "{name}");
                    assert_eq!(hints["idempotentHint"], true, "{name}");
                }
                // An observation that is not read only keeps a state of its connection, and the
                // catalogue says so, without a list of names.
                assert_eq!(
                    effect == "observe" && hints["readOnlyHint"] == false,
                    command["connection_state"] == true,
                    "{name}"
                );
                if effect == "observe" {
                    assert_eq!(hints["destructiveHint"], false, "{name}");
                }
                assert_eq!(hints["openWorldHint"], effect == "external", "{name}");
                if effect == "destroy" {
                    assert_eq!(hints["destructiveHint"], true, "{name}");
                }
                assert!(
                    tool["description"]
                        .as_str()
                        .is_some_and(|text| text.contains(&format!("Class of effect: {effect}."))),
                    "{name}"
                );
            }
            for (module, set) in MODULES {
                for decl in set.commands {
                    let listed = tools.iter().any(|tool| tool["name"] == decl.name);
                    assert_eq!(listed, present.contains(&module), "{}", decl.name);
                }
            }
            // Each domain of an absent module answers that the module is absent: its commands,
            // and any other name of the domain.
            let absent: Vec<String> = MODULES
                .iter()
                .filter(|(module, _)| !present.contains(module))
                .flat_map(|(module, set)| {
                    set.commands
                        .iter()
                        .map(|decl| decl.name.to_owned())
                        .chain([format!("{module}.nothing.list")])
                })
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
        // Both servers, with the option `rmcp`.
        #[cfg(feature = "rmcp")]
        assert_eq!(lists[0], lists[1], "both servers list the same tools");
    }
    Ok(())
}

#[test]
fn structured_content_conforms_even_failed() -> Outcome {
    for served in BOTH {
        let (server, host) = mcp_over(&["garden"], all_by(1_000)?)?;
        let catalogue: Value = serde_json::from_slice(&host.catalog())?;
        let schema_of = |name: &str| {
            catalogue["commands"]
                .as_array()
                .and_then(|commands| commands.iter().find(|command| command["name"] == name))
                .map(|command| envelope_schema(command["result_schema"].clone()))
        };
        let lines = session(
            served,
            server,
            &[
                call_latest(1, "garden.plant.list", json!({})),
                call_latest(2, "garden.plant.move", json!({"meters": 1e9})),
            ],
        )?;
        for (lines, name) in lines.iter().zip(["garden.plant.list", "garden.plant.move"]) {
            let schema = schema_of(name).ok_or("a schema")?;
            let validator =
                jsonschema::validator_for(&schema).map_err(|error| error.to_string())?;
            let structured = &answer_of(lines)?["result"]["structuredContent"];
            let faults: Vec<String> = validator
                .iter_errors(structured)
                .map(|error| format!("{error} at {}", error.instance_path()))
                .collect();
            assert!(
                faults.is_empty(),
                "{served:?} {name}: {faults:#?}\n{structured}"
            );
        }
    }
    Ok(())
}

#[test]
fn elicitation_shows_plan_and_token_without_confirming() -> Outcome {
    let elicits =
        || meta_with(json!({"io.modelcontextprotocol/clientCapabilities": {"elicitation": {}}}));
    let moved = json!({"plant": "rose", "meters": 1.0});
    for served in BOTH {
        let (server, host) = mcp_over(&["garden"], McpSettings::default())?;
        let lines = session(
            served,
            server,
            &[call_with_meta(
                1,
                "garden.plant.move",
                moved.clone(),
                elicits(),
            )],
        )?;
        let asked = &answer_of(&lines[0])?["result"];
        assert_eq!(asked["resultType"], "input_required", "{served:?}: {asked}");
        let question = &asked["inputRequests"]["confirmation"];
        assert_eq!(question["method"], "elicitation/create", "{served:?}");
        let state = asked["requestState"].as_str().ok_or("a requestState")?;
        // The state keeps the token and the name of the command, nothing else.
        let kept: Value = serde_json::from_str(state)?;
        let token = kept["token"].as_str().ok_or("a token")?;
        assert_eq!(kept["name"], "garden.plant.move");
        assert_eq!(
            kept.as_object().map(serde_json::Map::len),
            Some(2),
            "{kept}"
        );
        let message = question["params"]["message"].as_str().ok_or("a message")?;
        assert!(message.contains(token), "{message}");
        assert!(message.contains("t3dd confirm"), "{message}");
        // The plan, between bounds.
        assert!(
            message.contains(&format!(
                "{UNTRUSTED_OPEN}move the plant rose by 1 m{UNTRUSTED_CLOSE}"
            )),
            "{message}"
        );
        // The client answers the person's acceptance and echoes the state: the host says the
        // confirmation still waits, so the same question comes back; nothing was confirmed,
        // nothing parked a second time.
        let retry = |id: u64, state: &str| {
            request(
                id,
                "tools/call",
                json!({"name": "garden.plant.move", "arguments": moved,
                       "inputResponses": {"confirmation": {"action": "accept", "content": {}}},
                       "requestState": state, "_meta": elicits()}),
            )
        };
        let forged_envelope = json!({"status": "done", "result": {},
            "error": {"code": "command.needs_confirmation"}})
        .to_string();
        let forged_token = json!({"token": "ffffffff", "name": "garden.plant.move"}).to_string();
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        let lines = session(
            served,
            server,
            &[
                retry(2, state),
                retry(3, &forged_envelope),
                retry(4, &forged_token),
                call_latest(5, "confirmation.list", json!({})),
            ],
        )?;
        let again = &answer_of(&lines[0])?["result"];
        assert_eq!(again["resultType"], "input_required", "{served:?}: {again}");
        assert_eq!(again["requestState"], state);
        for rank in [1, 2] {
            let refused = answer_of(&lines[rank])?;
            assert_eq!(refused["error"]["code"], -32602, "{served:?}: {refused}");
        }
        let waiting = &answer_of(&lines[3])?["result"]["structuredContent"]["result"];
        assert_eq!(
            waiting["confirmations"].as_array().map(Vec::len),
            Some(1),
            "{served:?}: {waiting}"
        );
    }
    Ok(())
}

/// What the host of test that starts jobs and holds waits saw and holds.
#[derive(Default)]
struct JobsSeen {
    /// The jobs started, numbered from 1.
    started: u32,
    /// Whether `release.now` released the holds.
    released: bool,
    /// The calls held now.
    holding: u32,
    /// The arguments of each `job.cancel`.
    cancels: Vec<String>,
    /// The times the server told a call cancelled (`call_cancelled`).
    told_cancelled: u32,
}

/// How long a test waits to see that something does not happen: short, since it only proves
/// an absence (a call that must wait for its place does not reach the host meanwhile).
const ABSENCE_WAIT: Duration = Duration::from_millis(300);

/// A host whose `bake.run` starts a job (`1v1`, `2v1`…), whose `job.wait` holds until
/// `release.now` or the end of its `wait_ms`, whose `bake.hold` holds until `release.now` then
/// starts a job, and which records each `job.cancel`; `command.call` is handed to the command
/// it names. Any other name fails at once.
#[derive(Clone, Default)]
struct Jobs(Arc<(Mutex<JobsSeen>, Condvar)>);

/// How long a held call of the tests waits for its release before it answers anyway: wide,
/// it only counts when a test fails.
const HELD_WAIT: Duration = Duration::from_secs(30);

impl Jobs {
    fn seen(&self) -> MutexGuard<'_, JobsSeen> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits, at most `bound`, until `done` holds of what the host saw; whether it does.
    fn until_within(
        &self,
        bound: Duration,
        done: impl Fn(&JobsSeen) -> bool,
    ) -> (MutexGuard<'_, JobsSeen>, bool) {
        let seen = self.seen();
        let (seen, timed_out) = self
            .0
            .1
            .wait_timeout_while(seen, bound, |seen| !done(seen))
            .unwrap_or_else(PoisonError::into_inner);
        (seen, !timed_out.timed_out())
    }

    /// Waits (bounded) until `done` holds of what the host saw; an error when it never does.
    fn until(&self, done: impl Fn(&JobsSeen) -> bool) -> Result<MutexGuard<'_, JobsSeen>, String> {
        match self.until_within(HELD_WAIT, done) {
            (seen, true) => Ok(seen),
            (_, false) => Err("what the test waited for never came".to_owned()),
        }
    }

    /// Whether no server holds it any more: only this one is left, nothing can call it again.
    fn alone(&self) -> bool {
        Arc::strong_count(&self.0) == 1
    }

    /// Releases the held calls.
    fn release(&self, seen: &mut JobsSeen) {
        seen.released = true;
        self.0.1.notify_all();
    }

    /// A step that waits until `done` holds.
    fn step_until(&self, done: impl Fn(&JobsSeen) -> bool + Send + 'static) -> Step {
        let jobs = self.clone();
        Step::Do(Box::new(move || jobs.until(done).map(drop)))
    }

    /// A started job.
    fn start(&self) -> Vec<u8> {
        let job = {
            let mut seen = self.seen();
            seen.started += 1;
            seen.started
        };
        json!({"format": "t3dd.result.v1", "status": "pending", "result": null,
               "job": format!("{job}v1")})
        .to_string()
        .into_bytes()
    }
}

/// The wait the arguments `args` of `job.wait` ask, in milliseconds.
fn wait_of(args: &str) -> u64 {
    let args: Value = serde_json::from_str(args).unwrap_or_default();
    args["wait_ms"].as_u64().unwrap_or_default()
}

/// A call of the host that panics, as a host with a defect does.
#[expect(clippy::panic, reason = "a host of test whose call fails")]
fn fail_the_call() -> Vec<u8> {
    panic!("the host of the test fails this call")
}

impl McpHost for Jobs {
    fn generation(&self) -> u64 {
        1
    }

    fn catalog(&self) -> Vec<u8> {
        catalogue_of(&[
            "bake.hold",
            "bake.run",
            "boom.now",
            "job.cancel",
            "job.wait",
            "release.now",
        ])
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        match call.name {
            "bake.run" => self.start(),
            // The command it names, with the arguments it hands on.
            "command.call" => {
                let wrapped: Value = serde_json::from_str(call.args).unwrap_or_default();
                let args = wrapped["args"].to_string();
                let name = wrapped["name"].as_str().unwrap_or_default();
                self.call(&HostCall::new(name, &args))
            }
            "boom.now" => fail_the_call(),
            "job.cancel" => {
                self.seen().cancels.push(call.args.to_owned());
                self.0.1.notify_all();
                done(json!({"stopped": true}))
            }
            "release.now" => {
                // It waits (bounded) for a call to be held, then releases it: a server that
                // served the calls one after the other would see none.
                let (mut seen, saw_a_wait) = self.until_within(HELD_WAIT, |seen| seen.holding > 0);
                self.release(&mut seen);
                done(json!({"saw_a_wait": saw_a_wait}))
            }
            "job.wait" if wait_of(call.args) == 0 => {
                done(json!({"released": self.seen().released, "waited": false}))
            }
            held @ ("job.wait" | "bake.hold") => {
                let bound = if held == "job.wait" {
                    Duration::from_millis(wait_of(call.args)).min(HELD_WAIT)
                } else {
                    HELD_WAIT
                };
                self.seen().holding += 1;
                self.0.1.notify_all();
                let (mut seen, released) = self.until_within(bound, |seen| seen.released);
                seen.holding -= 1;
                self.0.1.notify_all();
                drop(seen);
                if held == "bake.hold" {
                    self.start()
                } else {
                    done(json!({"released": released, "waited": true}))
                }
            }
            unexpected => json!({"format": "t3dd.result.v1", "status": "failed", "result": null,
                                 "error": {"code": "test.unexpected_call", "message": unexpected}})
            .to_string()
            .into_bytes(),
        }
    }

    fn call_cancelled(&self, _cancelled: &AtomicBool) {
        self.seen().told_cancelled += 1;
        self.0.1.notify_all();
    }
}

#[test]
fn cancelled_call_cancels_its_job() -> Outcome {
    for served in BOTH {
        let host = Jobs::default();
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        steps(
            served,
            server,
            vec![
                Step::Send(call_latest(1, "bake.run", json!({}))),
                Step::Post(cancel(1)),
                host.step_until(|seen| !seen.cancels.is_empty()),
            ],
        )?;
        assert_eq!(host.seen().cancels, [r#"{"id":"1v1"}"#], "{served:?}");
    }
    Ok(())
}

#[test]
fn a_cancel_during_the_call_cancels_the_job_it_launched() -> Outcome {
    for served in BOTH {
        let host = Jobs::default();
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        steps(
            served,
            server,
            vec![
                Step::Post(call_latest(1, "bake.hold", json!({}))),
                host.step_until(|seen| seen.holding > 0),
                Step::Post(cancel(1)),
                Step::Send(call_latest(2, "release.now", json!({}))),
                host.step_until(|seen| !seen.cancels.is_empty()),
            ],
        )?;
        assert_eq!(host.seen().cancels, [r#"{"id":"1v1"}"#], "{served:?}");
    }
    Ok(())
}

#[test]
fn followed_jobs_are_bounded() -> Outcome {
    // The count of forgotten jobs, read on the plan B.
    let host = Jobs::default();
    let mut server = McpServer::new(
        Box::new(host.clone()),
        McpSettings::default().with_followed_jobs(2)?,
    );
    for id in 1..=3 {
        plan_b_exchange(&mut server, &call_latest(id, "bake.run", json!({})))?;
    }
    let input = input_of(&[cancel(1), cancel(3)]);
    let mut output = Vec::new();
    serve_lines(
        &mut server,
        Box::new(std::io::Cursor::new(input)),
        &mut output,
    )?;
    assert_eq!(server.forgotten_jobs(), 1);
    // The first job was forgotten for the third, never cancelled: only the third is.
    assert_eq!(host.seen().cancels, [r#"{"id":"3v1"}"#]);
    for served in BOTH {
        let host = Jobs::default();
        let server = McpServer::new(
            Box::new(host.clone()),
            McpSettings::default().with_followed_jobs(2)?,
        );
        let mut script: Vec<Step> = (1..=3)
            .map(|id| Step::Send(call_latest(id, "bake.run", json!({}))))
            .collect();
        // Both servers end only once every cancellation is dealt with (amendment 30, point 8):
        // a cancellation of the first, forgotten, would be seen here. The second is the witness
        // that cancellations are seen at all.
        script.extend([
            Step::Post(cancel(1)),
            Step::Post(cancel(2)),
            Step::Post(cancel(3)),
        ]);
        steps(served, server, script)?;
        let mut cancels = host.seen().cancels.clone();
        cancels.sort();
        assert_eq!(
            cancels,
            [r#"{"id":"2v1"}"#, r#"{"id":"3v1"}"#],
            "{served:?}"
        );
    }
    Ok(())
}

#[test]
fn another_request_served_during_a_job_wait() -> Outcome {
    for served in BOTH {
        let server = McpServer::new(Box::new(Jobs::default()), McpSettings::default());
        let answers = session_unwaited(
            served,
            server,
            &[
                call_latest(1, "job.wait", json!({"id": "1v1", "wait_ms": 60_000})),
                call_latest(2, "release.now", json!({})),
            ],
        )?;
        let result = |id| -> Result<Value, Box<dyn std::error::Error>> {
            Ok(answer_to(&answers, &json!(id))?["result"]["structuredContent"]["result"].clone())
        };
        assert_eq!(result(2)?["saw_a_wait"], true, "{served:?}: {answers:?}");
        assert_eq!(result(1)?["released"], true, "{served:?}: {answers:?}");
    }
    Ok(())
}

/// A step that releases the held calls of `host`, as `release.now` does, from the test.
fn release(host: &Jobs) -> Step {
    let host = host.clone();
    Step::Do(Box::new(move || {
        host.release(&mut host.seen());
        Ok(())
    }))
}

#[test]
fn past_the_concurrent_calls_a_wait_does_not_wait() -> Outcome {
    // One place: the first wait holds it; the next ones, direct or handed on by `command.call`,
    // are served at once with a wait of 0, while the first still waits.
    for served in BOTH {
        let host = Jobs::default();
        let server = McpServer::new(
            Box::new(host.clone()),
            McpSettings::default().with_concurrent_calls(1)?,
        );
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(call_latest(
                    1,
                    "job.wait",
                    json!({"id": "1v1", "wait_ms": 60_000}),
                )),
                host.step_until(|seen| seen.holding > 0),
                // A wait handed on by `command.call`.
                Step::Send(call_latest(
                    2,
                    "command.call",
                    json!({"name": "job.wait", "args": {"id": "1v1", "wait_ms": 60_000}}),
                )),
                Step::Send(call_latest(
                    3,
                    "job.wait",
                    json!({"id": "1v1", "wait_ms": 60_000}),
                )),
                release(&host),
            ],
        )?;
        for (rank, id) in [(2, 2), (3, 3)] {
            let answer = answer_to(&lines[rank], &json!(id))?;
            assert_eq!(
                answer["result"]["structuredContent"]["result"],
                json!({"released": false, "waited": false}),
                "{served:?}: {answer}"
            );
        }
        assert_eq!(host.seen().holding, 0, "{served:?}");
    }
    Ok(())
}

#[test]
fn repeated_cancels_of_a_wait_leave_nothing_behind() -> Outcome {
    for served in BOTH {
        let host = Jobs::default();
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(call_latest(
                    1,
                    "job.wait",
                    json!({"id": "1v1", "wait_ms": 60_000}),
                )),
                host.step_until(|seen| seen.holding > 0),
                Step::Post(cancel(1)),
                Step::Post(cancel(1)),
                Step::Post(cancel(1)),
                Step::Send(call_latest(2, "release.now", json!({}))),
                host.step_until(|seen| seen.holding == 0),
                // The cancelled wait is over: a later request that reuses its identifier is
                // answered.
                Step::Send(call_latest(3, "bake.run", json!({}))),
                Step::Send(call_latest(1, "bake.run", json!({}))),
            ],
        )?;
        let reused = answer_to(&lines[8], &json!(1))?;
        assert_eq!(
            reused["result"]["structuredContent"]["status"], "pending",
            "{served:?}: {reused}"
        );
        // The cancelled wait was never answered.
        assert!(
            lines
                .iter()
                .flatten()
                .filter(|line| line["id"] == 1)
                .all(|line| line["result"]["structuredContent"]["status"] == "pending"),
            "{served:?}"
        );
    }
    Ok(())
}

#[test]
fn a_panic_of_the_host_answers_an_error() -> Outcome {
    for served in BOTH {
        let server = McpServer::new(Box::new(Jobs::default()), McpSettings::default());
        let lines = steps(
            served,
            server,
            vec![
                Step::Send(call_latest(1, "boom.now", json!({}))),
                Step::Send(call_latest(2, "bake.run", json!({}))),
            ],
        )?;
        let failed = answer_of(&lines[0])?;
        assert_eq!(failed["error"]["code"], -32603, "{served:?}: {failed}");
        // The server goes on.
        let next = answer_of(&lines[1])?;
        assert_eq!(
            next["result"]["structuredContent"]["job"], "1v1",
            "{served:?}: {next}"
        );
    }
    Ok(())
}

#[test]
fn a_reused_identifier_cancels_its_latest_job() -> Outcome {
    for served in BOTH {
        let host = Jobs::default();
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        steps(
            served,
            server,
            vec![
                Step::Send(call_latest(1, "bake.run", json!({}))),
                // The first call is answered: a client may take its identifier again.
                Step::Send(call_latest(1, "bake.run", json!({}))),
                Step::Post(cancel(1)),
                host.step_until(|seen| !seen.cancels.is_empty()),
            ],
        )?;
        assert_eq!(host.seen().cancels, [r#"{"id":"2v1"}"#], "{served:?}");
    }
    Ok(())
}

#[test]
fn a_text_called_through_command_call_is_bounded() -> Outcome {
    let bounded = format!("{UNTRUSTED_OPEN}{PLANT_NAME}{UNTRUSTED_CLOSE}");
    for served in BOTH {
        let (server, _host) = mcp_over(&["garden"], McpSettings::default())?;
        let lines = session(
            served,
            server,
            &[
                call_latest(
                    1,
                    "command.call",
                    json!({"name": "garden.plant.get", "args": {}}),
                ),
                call_latest(2, "garden.plant.get", json!({})),
            ],
        )?;
        // The two calls; the last step holds what the end of the input wrote.
        for lines in &lines[..2] {
            let answer = answer_of(lines)?;
            let text = answer["result"]["content"][0]["text"]
                .as_str()
                .ok_or_else(|| format!("a text block: {answer}"))?;
            let copied: Value = serde_json::from_str(text)?;
            assert_eq!(
                copied["result"]["name"],
                bounded.as_str(),
                "{served:?}: {text}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_wait_written_just_before_the_end_is_answered() -> Outcome {
    for served in BOTH {
        // Under `rmcp`, longer than its drain after the end of its input (5 s in `rmcp`
        // 3.11.0); the plan B has no drain, any wait shows it.
        let wait_ms: u64 = match served {
            #[cfg(feature = "rmcp")]
            Served::Rmcp => 6_000,
            Served::PlanB => 300,
        };
        let host = Jobs::default();
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        let lines = written_then_closed(
            served,
            server,
            &[
                // A job launched and followed: the end of the input must not cancel it.
                call_latest(1, "bake.run", json!({})),
                call_latest(2, "job.wait", json!({"id": "1v1", "wait_ms": wait_ms})),
            ],
        )?;
        let launched = answer_to(&lines, &json!(1))?;
        assert_eq!(
            launched["result"]["structuredContent"]["job"], "1v1",
            "{served:?}"
        );
        let answer = answer_to(&lines, &json!(2))?;
        assert_eq!(
            answer["result"]["structuredContent"]["result"]["waited"], true,
            "{served:?}: {answer}"
        );
        // The server stopping cancels nothing.
        assert!(
            host.seen().cancels.is_empty(),
            "{served:?}: {:?}",
            host.seen().cancels
        );
    }
    Ok(())
}

#[test]
fn an_elicitation_through_command_call_is_asked_again() -> Outcome {
    let elicits =
        meta_with(json!({"io.modelcontextprotocol/clientCapabilities": {"elicitation": {}}}));
    let args = json!({"name": "garden.plant.move", "args": {"plant": "rose", "meters": 1.0}});
    for served in BOTH {
        let (server, host) = mcp_over(&["garden"], McpSettings::default())?;
        let lines = session(
            served,
            server,
            &[call_with_meta(
                1,
                "command.call",
                args.clone(),
                elicits.clone(),
            )],
        )?;
        let asked = &answer_of(&lines[0])?["result"];
        assert_eq!(asked["resultType"], "input_required", "{served:?}: {asked}");
        let state = asked["requestState"].as_str().ok_or("a requestState")?;
        let retry = request(
            2,
            "tools/call",
            json!({"name": "command.call", "arguments": args,
                   "inputResponses": {"confirmation": {"action": "accept", "content": {}}},
                   "requestState": state, "_meta": elicits}),
        );
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        let lines = session(served, server, &[retry])?;
        let again = &answer_of(&lines[0])?["result"];
        assert_eq!(again["resultType"], "input_required", "{served:?}: {again}");
        assert_eq!(again["requestState"], state);
        // Asked again, nothing parked a second time.
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        let lines = session(
            served,
            server,
            &[call_latest(3, "confirmation.list", json!({}))],
        )?;
        let waiting = &answer_of(&lines[0])?["result"]["structuredContent"]["result"];
        assert_eq!(
            waiting["confirmations"].as_array().map(Vec::len),
            Some(1),
            "{served:?}: {waiting}"
        );
    }
    Ok(())
}

#[test]
fn http_a_cancel_during_the_call_cancels_the_job_it_launched() -> Outcome {
    let host = Jobs::default();
    let mut server = McpServer::new(Box::new(host.clone()), McpSettings::default());
    let hold = call_latest(1, "bake.hold", json!({})).to_string();
    let HttpStep::Call(call) = answer_http(&mut server, &post(hold.as_bytes())) else {
        return Err("a call to serve without the server".into());
    };
    let calling = call_in_thread(call);
    drop(host.until(|seen| seen.holding > 0)?);
    let cancelled = cancel(1).to_string();
    let reply = answered_http(
        answer_http(&mut server, &post(cancelled.as_bytes())),
        &mut server,
    );
    assert_eq!(reply.status, 202);
    host.release(&mut host.seen());
    let called = called_within(&calling, HELD_WAIT)?;
    let reply = answered_http(finish_http(&mut server, called), &mut server);
    // No answer to a cancelled call; the job it launched is cancelled.
    assert_eq!(
        reply.status,
        202,
        "{:?}",
        String::from_utf8_lossy(&reply.body)
    );
    assert_eq!(host.seen().cancels, [r#"{"id":"1v1"}"#]);
    Ok(())
}

#[test]
fn http_holds_the_bound_of_concurrent_calls() -> Outcome {
    let host = Jobs::default();
    let mut server = McpServer::new(
        Box::new(host.clone()),
        McpSettings::default().with_concurrent_calls(1)?,
    );
    let hold = call_latest(1, "bake.hold", json!({})).to_string();
    let HttpStep::Call(first) = answer_http(&mut server, &post(hold.as_bytes())) else {
        return Err("a call to serve without the server".into());
    };
    let first = call_in_thread(first);
    drop(host.until(|seen| seen.holding > 0)?);
    let run = call_latest(2, "bake.run", json!({})).to_string();
    let HttpStep::Call(second) = answer_http(&mut server, &post(run.as_bytes())) else {
        return Err("a call to serve without the server".into());
    };
    let second = call_in_thread(second);
    // The one place is held: the second call does not reach the host meanwhile.
    let (seen, reached) = host.until_within(ABSENCE_WAIT, |seen| seen.started > 0);
    drop(seen);
    assert!(!reached, "a second call ran past mcp.concurrent_calls");
    host.release(&mut host.seen());
    for calling in [first, second] {
        let called = called_within(&calling, HELD_WAIT)?;
        let reply = answered_http(finish_http(&mut server, called), &mut server);
        assert_eq!(reply.status, 200);
    }
    assert_eq!(host.seen().started, 2);
    Ok(())
}

#[test]
fn a_reused_identifier_cancels_only_the_job_its_call_launched() -> Outcome {
    for served in BOTH {
        let host = Jobs::default();
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        steps(
            served,
            server,
            vec![
                // The request 7 launches 1v1 and is answered.
                Step::Send(call_latest(7, "bake.run", json!({}))),
                // The identifier taken again, by a call that launches nothing, then cancelled.
                Step::Post(call_latest(
                    7,
                    "job.wait",
                    json!({"id": "1v1", "wait_ms": 60_000}),
                )),
                host.step_until(|seen| seen.holding > 0),
                Step::Post(cancel(7)),
                Step::Send(call_latest(8, "release.now", json!({}))),
                host.step_until(|seen| seen.holding == 0),
            ],
        )?;
        assert!(
            host.seen().cancels.is_empty(),
            "{served:?}: {:?}",
            host.seen().cancels
        );
    }
    Ok(())
}

#[test]
fn a_call_cancelled_before_its_place_never_reaches_the_host() -> Outcome {
    for served in BOTH {
        let host = Jobs::default();
        let server = McpServer::new(
            Box::new(host.clone()),
            McpSettings::default().with_concurrent_calls(1)?,
        );
        steps(
            served,
            server,
            vec![
                Step::Post(call_latest(
                    1,
                    "job.wait",
                    json!({"id": "1v1", "wait_ms": 60_000}),
                )),
                host.step_until(|seen| seen.holding > 0),
                // It waits for the place the wait holds, and is cancelled meanwhile.
                Step::Post(call_latest(2, "bake.run", json!({}))),
                Step::Post(cancel(2)),
                // Answered after the cancellation was read.
                Step::Send(request(3, "ping", json!({}))),
                release(&host),
                host.step_until(|seen| seen.holding == 0),
            ],
        )?;
        assert_eq!(host.seen().started, 0, "{served:?}: the cancelled call ran");
    }
    Ok(())
}

#[test]
fn a_message_of_exactly_the_bound_is_read() -> Outcome {
    let least = least_unsigned(McpSettings::MAX_MESSAGE_BYTES)?;
    let max = usize::try_from(least)?;
    let settings = McpSettings::default().with_max_message_bytes(least)?;
    let mut list = request(1, "tools/list", json!({"_meta": meta_latest(), "pad": ""}));
    let short = list.to_string().len();
    list["params"]["pad"] = Value::from("x".repeat(max - short));
    assert_eq!(list.to_string().len(), max);
    for served in BOTH {
        let (server, _host) = mcp_over(&[], settings.clone())?;
        let lines = session(served, server, std::slice::from_ref(&list))?;
        let answer = answer_of(&lines[0])?;
        assert!(answer["result"]["tools"].is_array(), "{served:?}: {answer}");
    }
    Ok(())
}

/// A host whose catalogue cannot be read.
struct Unreadable;

impl McpHost for Unreadable {
    fn generation(&self) -> u64 {
        1
    }

    fn catalog(&self) -> Vec<u8> {
        b"not a catalogue".to_vec()
    }

    fn call(&self, _call: &HostCall<'_>) -> Vec<u8> {
        done(json!({}))
    }
}

#[test]
fn an_unreadable_catalogue_is_said_by_the_list() -> Outcome {
    for served in BOTH {
        let server = McpServer::new(Box::new(Unreadable), McpSettings::default());
        let lines = session(
            served,
            server,
            &[
                // A call does not stop on it, and says nothing of it.
                call_latest(1, "session.info", json!({})),
                request(2, "tools/list", json!({"_meta": meta_latest()})),
            ],
        )?;
        let called = answer_of(&lines[0])?;
        assert_eq!(called["result"]["isError"], false, "{served:?}: {called}");
        let error = &answer_of(&lines[1])?["error"];
        assert!(
            error["message"]
                .as_str()
                .is_some_and(|message| message.contains("unreadable")),
            "{served:?}: {error}"
        );
    }
    Ok(())
}

#[test]
fn a_call_rmcp_refuses_lets_the_server_end() -> Outcome {
    // Calls `rmcp` refuses or answers without their identifier: never waited for at the end.
    let no_id = json!({"jsonrpc": "2.0", "id": null, "method": "tools/call",
                       "params": {"name": "bake.run", "arguments": {}, "_meta": meta_latest()}});
    let no_version = json!({"id": 9, "method": "tools/call",
                            "params": {"name": "bake.run", "arguments": {}, "_meta": meta_latest()}});
    for served in BOTH {
        for refused in [&no_id, &no_version] {
            let server = McpServer::new(Box::new(Jobs::default()), McpSettings::default());
            // `written_then_closed` fails when the server does not end in time.
            written_then_closed(
                served,
                server,
                &[call_latest(1, "bake.run", json!({})), refused.clone()],
            )?;
        }
    }
    Ok(())
}

#[test]
fn a_job_cancelled_just_before_the_end_is_cancelled() -> Outcome {
    // The cancellation races the end of the server: played many times.
    const ROUNDS: u32 = 20;
    for served in BOTH {
        for round in 0..ROUNDS {
            let host = Jobs::default();
            let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
            steps(
                served,
                server,
                vec![
                    Step::Send(call_latest(1, "bake.run", json!({}))),
                    // Cancelled, and the input closed at once.
                    Step::Post(cancel(1)),
                ],
            )?;
            assert_eq!(
                host.seen().cancels,
                [r#"{"id":"1v1"}"#],
                "{served:?}, round {round}"
            );
        }
    }
    Ok(())
}

#[test]
fn http_a_call_cancelled_while_it_waits_for_its_place_leaves_at_once() -> Outcome {
    let host = Jobs::default();
    let mut server = McpServer::new(
        Box::new(host.clone()),
        McpSettings::default().with_concurrent_calls(1)?,
    );
    let hold = call_latest(1, "bake.hold", json!({})).to_string();
    let HttpStep::Call(first) = answer_http(&mut server, &post(hold.as_bytes())) else {
        return Err("a call to serve without the server".into());
    };
    let first = call_in_thread(first);
    drop(host.until(|seen| seen.holding > 0)?);
    let run = call_latest(2, "bake.run", json!({})).to_string();
    let HttpStep::Call(second) = answer_http(&mut server, &post(run.as_bytes())) else {
        return Err("a call to serve without the server".into());
    };
    let second = call_in_thread(second);
    let cancelled = cancel(2).to_string();
    let reply = answered_http(
        answer_http(&mut server, &post(cancelled.as_bytes())),
        &mut server,
    );
    assert_eq!(reply.status, 202);
    // Its thread comes back while the place is still held, the host never called.
    let called = called_within(&second, HELD_WAIT)?;
    assert_eq!(host.seen().holding, 1);
    let reply = answered_http(finish_http(&mut server, called), &mut server);
    assert_eq!(reply.status, 202);
    host.release(&mut host.seen());
    let called = called_within(&first, HELD_WAIT)?;
    assert_eq!(
        answered_http(finish_http(&mut server, called), &mut server).status,
        200
    );
    // Only the held call started a job.
    assert_eq!(host.seen().started, 1);
    Ok(())
}

#[test]
fn http_past_the_bound_a_wait_does_not_wait() -> Outcome {
    let host = Jobs::default();
    let mut server = McpServer::new(
        Box::new(host.clone()),
        McpSettings::default().with_concurrent_calls(1)?,
    );
    let hold = call_latest(1, "bake.hold", json!({})).to_string();
    let HttpStep::Call(first) = answer_http(&mut server, &post(hold.as_bytes())) else {
        return Err("a call to serve without the server".into());
    };
    let first = call_in_thread(first);
    drop(host.until(|seen| seen.holding > 0)?);
    let wait = call_latest(2, "job.wait", json!({"id": "1v1", "wait_ms": 60_000})).to_string();
    let HttpStep::Call(waiting) = answer_http(&mut server, &post(wait.as_bytes())) else {
        return Err("a call to serve without the server".into());
    };
    let called = called_within(&call_in_thread(waiting), HELD_WAIT)?;
    let reply = answered_http(finish_http(&mut server, called), &mut server);
    let answer: Value = serde_json::from_slice(&reply.body)?;
    assert_eq!(
        answer["result"]["structuredContent"]["result"],
        json!({"released": false, "waited": false}),
        "{answer}"
    );
    host.release(&mut host.seen());
    let called = called_within(&first, HELD_WAIT)?;
    assert_eq!(
        answered_http(finish_http(&mut server, called), &mut server).status,
        200
    );
    Ok(())
}

#[test]
fn a_notification_before_the_session_stops_nothing() -> Outcome {
    for served in BOTH {
        let (server, _host) = mcp_over(&[], McpSettings::default())?;
        let lines = session(
            served,
            server,
            &[
                // Answered by the adapter alone: `rmcp` has no session yet.
                request(1, "tools/list", json!({"_meta": meta_latest()})),
                // Its cancellation, a notification before any session of `rmcp`.
                cancel(1),
                call_latest(2, "session.info", json!({})),
            ],
        )?;
        let called = answer_of(&lines[2])?;
        assert_eq!(
            called["result"]["structuredContent"]["status"], "done",
            "{served:?}: {called}"
        );
    }
    Ok(())
}

#[test]
fn a_request_named_like_the_ping_of_the_end_is_answered() -> Outcome {
    for served in BOTH {
        let server = McpServer::new(Box::new(Jobs::default()), McpSettings::default());
        let mut named = call_latest(0, "job.wait", json!({"id": "1v1", "wait_ms": 300}));
        named["id"] = json!("t3dd.end_of_input");
        let lines = written_then_closed(served, server, &[named])?;
        let answer = answer_to(&lines, &json!("t3dd.end_of_input"))?;
        assert_eq!(
            answer["result"]["structuredContent"]["result"]["waited"], true,
            "{served:?}: {answer}"
        );
    }
    Ok(())
}

#[test]
fn a_request_rmcp_refuses_opens_no_session() -> Outcome {
    // An `initialize` that the types of `rmcp` refuse (no parameters) opens no session of
    // `rmcp`: the notification after it must not reach it, and the call after is served.
    let initialize = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"});
    let initialized = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    for served in BOTH {
        let (server, _host) = mcp_over(&[], McpSettings::default())?;
        let lines = written_then_closed(
            served,
            server,
            &[
                initialize.clone(),
                initialized.clone(),
                call_latest(2, "session.info", json!({})),
            ],
        )?;
        let called = answer_to(&lines, &json!(2))?;
        assert_eq!(
            called["result"]["structuredContent"]["status"], "done",
            "{served:?}: {called}"
        );
    }
    Ok(())
}

#[test]
fn what_is_not_a_request_is_refused_alike_before_the_session() -> Outcome {
    let input = b"{not json\n{\"jsonrpc\":\"2.0\",\"id\":1}\n".to_vec();
    let mut seen = Vec::new();
    for served in BOTH {
        let (server, _host) = mcp_over(&[], McpSettings::default())?;
        let lines = bytes_then_closed(served, server, input.clone())?;
        let codes: Vec<(Value, Value)> = lines
            .iter()
            .map(|line| (line["id"].clone(), line["error"]["code"].clone()))
            .collect();
        assert_eq!(
            codes,
            [(Value::Null, json!(-32700)), (json!(1), json!(-32600))],
            "{served:?}: {lines:?}"
        );
        seen.push(codes);
    }
    // Both servers, with the option `rmcp`.
    #[cfg(feature = "rmcp")]
    assert_eq!(seen[0], seen[1]);
    Ok(())
}

#[test]
fn the_ping_of_the_end_takes_a_rank_past_the_highest() -> Outcome {
    // Requests named like the `ping` of the end, its ranks out of order: each is answered.
    let names = [
        "t3dd.end_of_input.4",
        "t3dd.end_of_input",
        "t3dd.end_of_input.1",
    ];
    for served in BOTH {
        let server = McpServer::new(Box::new(Jobs::default()), McpSettings::default());
        let calls: Vec<Value> = names
            .iter()
            .map(|name| {
                let mut named = call_latest(0, "job.wait", json!({"id": "1v1", "wait_ms": 100}));
                named["id"] = json!(name);
                named
            })
            .collect();
        let lines = written_then_closed(served, server, &calls)?;
        for name in names {
            answer_to(&lines, &json!(name)).map_err(|error| format!("{served:?}: {error}"))?;
        }
    }
    Ok(())
}

#[test]
fn the_opening_call_cancelled_gets_no_answer_at_the_end() -> Outcome {
    for served in BOTH {
        let host = Jobs::default();
        let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
        let lines = steps(
            served,
            server,
            vec![
                // The first request: it opens the session of `rmcp`.
                Step::Post(call_latest(1, "bake.hold", json!({}))),
                host.step_until(|seen| seen.holding > 0),
                Step::Post(cancel(1)),
                // Answered after the cancellation was read: the call is released only then,
                // never before its server knows it is cancelled.
                Step::Send(request(2, "ping", json!({}))),
                release(&host),
                host.step_until(|seen| seen.holding == 0),
            ],
        )?;
        // No line for the cancelled call, the end of the input included.
        let answered: Vec<&Value> = lines
            .iter()
            .flatten()
            .filter(|line| line["id"] == 1)
            .collect();
        assert!(answered.is_empty(), "{served:?}: {answered:?}");
        // The job it launched cancelled once.
        assert_eq!(host.seen().cancels, [r#"{"id":"1v1"}"#], "{served:?}");
    }
    Ok(())
}

#[test]
fn the_ping_of_the_end_past_the_greatest_rank() -> Outcome {
    let greatest = format!("t3dd.end_of_input.{}", u64::MAX);
    for served in BOTH {
        let server = McpServer::new(Box::new(Jobs::default()), McpSettings::default());
        let mut named = call_latest(0, "job.wait", json!({"id": "1v1", "wait_ms": 100}));
        named["id"] = json!(greatest);
        let lines = written_then_closed(served, server, &[named])?;
        let answer = answer_to(&lines, &json!(greatest))?;
        assert_eq!(
            answer["result"]["structuredContent"]["result"]["waited"], true,
            "{served:?}: {answer}"
        );
    }
    Ok(())
}

#[test]
fn mcp_list_ttl_ms_taken_while_the_session_stays_open() -> Outcome {
    // Pages of one tool: the list has several, each but the last with its cursor.
    let settings = all_by(1)?;
    let (mut server, _host) = mcp_over(&["garden"], settings.clone())?;
    let list = request(1, "tools/list", json!({"_meta": meta_latest()}));
    let before = plan_b_exchange(&mut server, &list)?;
    let before = &answer_of(&before)?["result"];
    assert_eq!(before["ttlMs"], settings.list_ttl_ms());
    assert!(before["nextCursor"].is_string(), "{before}");
    let builds = server.page_builds();
    // The same copy but for its value: its value alone changes what the server says.
    let ttl = settings.list_ttl_ms() / 2;
    let newer = settings.clone().with_list_ttl_ms(ttl)?;
    server.apply_settings(&newer);
    // Applied, the pages are only marked stale: none is made under the settings applied (under
    // the lock of a server held under one); the next request makes them again, once.
    assert_eq!(server.page_builds(), builds);
    let after = plan_b_exchange(&mut server, &list)?;
    assert_eq!(server.page_builds(), builds + 1);
    // The same tools: no list changed to tell, only the answer, of the new freshness; its
    // cursors those of the one generation of the catalogue.
    assert_eq!(after.len(), 1, "{after:?}");
    let after = &answer_of(&after)?["result"];
    assert_eq!(after["ttlMs"], ttl);
    assert_eq!(after["tools"], before["tools"]);
    assert_eq!(after["nextCursor"], before["nextCursor"]);
    let next = request(
        3,
        "tools/list",
        json!({"_meta": meta_latest(), "cursor": after["nextCursor"]}),
    );
    let page = plan_b_exchange(&mut server, &next)?;
    assert_eq!(answer_of(&page)?["result"]["ttlMs"], ttl, "{page:?}");
    let discover = request(2, "server/discover", json!({"_meta": meta_latest()}));
    let discovered = plan_b_exchange(&mut server, &discover)?;
    assert_eq!(answer_of(&discovered)?["result"]["ttlMs"], ttl);
    assert_eq!(server.page_builds(), builds + 1);
    // The same copy again: nothing is made again.
    server.apply_settings(&newer);
    assert_eq!(server.page_builds(), builds + 1);
    Ok(())
}

/// The text block of the result an answer of HTTP carries.
fn text_block(reply: &HttpReply) -> Result<String, Box<dyn std::error::Error>> {
    let answer: Value = serde_json::from_slice(&reply.body)?;
    Ok(answer["result"]["content"][0]["text"]
        .as_str()
        .ok_or_else(|| format!("a text block: {answer}"))?
        .to_owned())
}

#[test]
fn mcp_text_mirror_taken_while_the_session_stays_open() -> Outcome {
    let settings = McpSettings::default();
    assert_eq!(settings.text_mirror(), TextMirror::Json);
    let (mut server, _host) = mcp_over(&["garden"], settings.clone())?;
    let body = call_latest(1, "session.info", json!({})).to_string();
    // A call in flight when the settings change ends with those it started with.
    let in_flight = answer_http(&mut server, &post(body.as_bytes()));
    assert!(matches!(in_flight, HttpStep::Call(_)));
    // The same copy but for its value: its value alone changes what the server writes.
    server.apply_settings(&settings.clone().with_text_mirror(TextMirror::Summary));
    let started = answered_http(in_flight, &mut server);
    let copied: Value = serde_json::from_str(&text_block(&started)?)?;
    assert_eq!(copied["status"], "done");
    // A call after: one line, the command and its status.
    let next = answered_http(
        answer_http(&mut server, &post(body.as_bytes())),
        &mut server,
    );
    assert_eq!(text_block(&next)?, "session.info done");
    Ok(())
}

#[test]
fn a_copy_posted_while_the_server_serves_takes_effect_at_the_next_request() -> Outcome {
    for served in BOTH {
        let settings = McpSettings::default();
        let (server, _host) = mcp_over(&["garden"], settings.clone())?;
        let inbox = server.settings_inbox();
        let ttl = settings.list_ttl_ms() / 2;
        let fresher = settings.clone().with_list_ttl_ms(ttl)?;
        let listed_ttl = ttl / 2;
        let listed = settings.clone().with_list_ttl_ms(listed_ttl)?;
        let summed = listed.clone().with_text_mirror(TextMirror::Summary);
        let list = |id| request(id, "tools/list", json!({"_meta": meta_latest()}));
        // Posted by the host while the server serves, between two requests.
        let post = |copy: McpSettings| -> Step {
            let inbox = inbox.clone();
            Step::Do(Box::new(move || {
                inbox.post(&copy);
                Ok(())
            }))
        };
        let lines = steps(
            served,
            server,
            vec![
                Step::Send(list(1)),
                post(fresher),
                // Taken at a discovery.
                Step::Send(request(
                    2,
                    "server/discover",
                    json!({"_meta": meta_latest()}),
                )),
                Step::Send(list(3)),
                post(listed),
                // Taken at a list.
                Step::Send(list(4)),
                post(summed),
                // Taken at a call.
                Step::Send(call_latest(5, "session.info", json!({}))),
            ],
        )?;
        assert_eq!(
            answer_of(&lines[0])?["result"]["ttlMs"],
            settings.list_ttl_ms(),
            "{served:?}"
        );
        assert_eq!(answer_of(&lines[2])?["result"]["ttlMs"], ttl, "{served:?}");
        assert_eq!(answer_of(&lines[3])?["result"]["ttlMs"], ttl, "{served:?}");
        assert_eq!(
            answer_of(&lines[5])?["result"]["ttlMs"],
            listed_ttl,
            "{served:?}"
        );
        assert_eq!(
            answer_of(&lines[7])?["result"]["content"][0]["text"],
            "session.info done",
            "{served:?}"
        );
    }
    Ok(())
}

#[test]
fn nothing_posted_nothing_taken_and_the_last_copy_wins() -> Outcome {
    let settings = McpSettings::default();
    let (mut server, _host) = mcp_over(&["garden"], settings.clone())?;
    let inbox = server.settings_inbox();
    let list = request(1, "tools/list", json!({"_meta": meta_latest()}));
    plan_b_exchange(&mut server, &list)?;
    let builds = server.page_builds();
    // Nothing posted: nothing taken, nothing made again.
    plan_b_exchange(&mut server, &list)?;
    assert_eq!(server.page_builds(), builds);
    assert_eq!(server.settings(), &settings);
    // Two copies between two requests: the last one, whole.
    let first = settings
        .clone()
        .with_list_ttl_ms(settings.list_ttl_ms() / 2)?
        .with_text_mirror(TextMirror::Summary);
    let last_ttl = settings.list_ttl_ms() / 4;
    let last = settings.clone().with_list_ttl_ms(last_ttl)?;
    inbox.post(&first);
    inbox.post(&last);
    let lines = plan_b_exchange(&mut server, &list)?;
    assert_eq!(answer_of(&lines)?["result"]["ttlMs"], last_ttl);
    assert_eq!(server.settings(), &last);
    assert_eq!(server.page_builds(), builds + 1);
    // Taken once: the next request takes nothing.
    plan_b_exchange(&mut server, &list)?;
    assert_eq!(server.page_builds(), builds + 1);
    Ok(())
}

/// What a host whose readings of the catalogue the test holds saw.
#[cfg(feature = "rmcp")]
#[derive(Default)]
struct CatalogueReadings {
    /// The readings of the catalogue begun.
    begun: u32,
    /// Whether a reading waits for the word of the test.
    held: bool,
    /// What the host saw, in order, each on its thread: a look at the generation of the
    /// catalogue, or a reading of the catalogue.
    seen: Vec<(ThreadId, Seen)>,
    /// The looks on the thread the test marked, when it marked them.
    marked: usize,
}

/// What a host whose readings of the catalogue the test holds saw, once.
#[cfg(feature = "rmcp")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seen {
    /// A look at the generation of the catalogue.
    Look,
    /// A reading of the catalogue.
    Reading,
}

#[cfg(feature = "rmcp")]
impl CatalogueReadings {
    /// The looks at the generation on `thread`.
    fn looks_on(&self, thread: ThreadId) -> usize {
        self.seen
            .iter()
            .filter(|seen| **seen == (thread, Seen::Look))
            .count()
    }

    /// The looks at the generation made on another thread than `serving` with no reading of
    /// the catalogue next to them, on their own thread: looks off the thread of the server that
    /// are part of no reading.
    fn looks_out_of_a_reading(&self, serving: ThreadId) -> Vec<ThreadId> {
        let seen = &self.seen;
        seen.iter()
            .enumerate()
            .filter(|(_, (thread, what))| *thread != serving && *what == Seen::Look)
            .filter(|(rank, (thread, _))| {
                let on_it = |(seen_on, _): &&(ThreadId, Seen)| seen_on == thread;
                let before = seen.iter().take(*rank).rev().find(on_it);
                let after = seen.iter().skip(rank + 1).find(on_it);
                !before
                    .into_iter()
                    .chain(after)
                    .any(|(_, beside)| *beside == Seen::Reading)
            })
            .map(|(_, (thread, _))| *thread)
            .collect()
    }
}

/// A host whose catalogue (`session.info` alone) is read, counted, and held while the test holds
/// it; which records the thread of each look at its generation and of each reading; whose calls
/// are answered at once.
#[cfg(feature = "rmcp")]
#[derive(Clone, Default)]
struct HeldCatalogue(Arc<(Mutex<CatalogueReadings>, Condvar)>);

#[cfg(feature = "rmcp")]
impl HeldCatalogue {
    fn readings(&self) -> MutexGuard<'_, CatalogueReadings> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A step that holds the readings of the catalogue, or lets them go.
    fn step_hold(&self, held: bool) -> Step {
        let host = self.clone();
        Step::Do(Box::new(move || {
            host.readings().held = held;
            host.0.1.notify_all();
            Ok(())
        }))
    }

    /// A step that waits (bounded) until `done` holds of what the host saw; `what` says it.
    fn step_until(
        &self,
        what: &'static str,
        done: impl Fn(&CatalogueReadings) -> bool + Send + 'static,
    ) -> Step {
        let host = self.clone();
        Step::Do(Box::new(move || {
            let readings = host.readings();
            let (_readings, waited) = host
                .0
                .1
                .wait_timeout_while(readings, HELD_WAIT, |readings| !done(readings))
                .unwrap_or_else(PoisonError::into_inner);
            if waited.timed_out() {
                return Err(format!("{what}: never seen"));
            }
            Ok(())
        }))
    }

    /// A step that marks the looks at the generation made on `thread` so far.
    fn step_mark(&self, thread: ThreadId) -> Step {
        let host = self.clone();
        Step::Do(Box::new(move || {
            let mut readings = host.readings();
            readings.marked = readings.looks_on(thread);
            Ok(())
        }))
    }
}

#[cfg(feature = "rmcp")]
impl McpHost for HeldCatalogue {
    fn generation(&self) -> u64 {
        self.readings()
            .seen
            .push((std::thread::current().id(), Seen::Look));
        self.0.1.notify_all();
        1
    }

    fn catalog(&self) -> Vec<u8> {
        let mut readings = self.readings();
        readings.begun += 1;
        readings
            .seen
            .push((std::thread::current().id(), Seen::Reading));
        self.0.1.notify_all();
        // Bounded: it only counts when a test fails.
        let _let_go = self
            .0
            .1
            .wait_timeout_while(readings, HELD_WAIT, |readings| readings.held)
            .unwrap_or_else(PoisonError::into_inner);
        catalogue_of(&["session.info"])
    }

    fn call(&self, _call: &HostCall<'_>) -> Vec<u8> {
        done(json!({}))
    }
}

#[cfg(feature = "rmcp")]
#[test]
fn calls_that_find_the_pages_stale_together_read_the_catalogue_once() -> Outcome {
    let host = HeldCatalogue::default();
    let settings = McpSettings::default();
    let server = McpServer::new(Box::new(host.clone()), settings.clone());
    let inbox = server.settings_inbox();
    let copy = settings
        .clone()
        .with_list_ttl_ms(settings.list_ttl_ms() / 2)?;
    // The server is served on this thread (`current_thread`): each request looks at the
    // generation of the catalogue here; a reading of it goes on a thread of blocking.
    let serving = std::thread::current().id();
    let lines = steps(
        Served::Rmcp,
        server,
        vec![
            // The first list reads the catalogue.
            Step::Send(request(1, "tools/list", json!({"_meta": meta_latest()}))),
            // A copy that changes the pages, posted; the next reading held.
            host.step_hold(true),
            Step::Do(Box::new(move || {
                inbox.post(&copy);
                Ok(())
            })),
            // A call takes the copy and reads the catalogue again, held.
            Step::Post(call_latest(2, "session.info", json!({}))),
            host.step_until("the second reading begun", |readings| readings.begun >= 2),
            host.step_mark(serving),
            // Another call looks at the generation while that reading is held: it finds the
            // pages stale too.
            Step::Post(call_latest(3, "session.info", json!({}))),
            host.step_until("the look of the third call", move |readings| {
                readings.looks_on(serving) > readings.marked
            }),
            // Answered on the thread of the server after the third call came to its wait.
            Step::Send(request(4, "ping", json!({}))),
            host.step_hold(false),
        ],
    )?;
    // Both calls answered, the catalogue read once for both.
    let answered: Vec<&Value> = lines.iter().flatten().collect();
    for id in [2, 3] {
        let answer = answered
            .iter()
            .find(|line| line["id"] == id)
            .ok_or_else(|| format!("the answer of the call {id}: {answered:?}"))?;
        assert_eq!(answer["result"]["isError"], false, "{answer}");
    }
    let readings = host.readings();
    assert_eq!(readings.begun, 2);
    // The call that waited for its turn found the catalogue fresh on the thread of the server:
    // no look at the generation on another thread but within a reading of the catalogue.
    assert_eq!(
        readings.looks_out_of_a_reading(serving),
        Vec::<ThreadId>::new(),
        "{:?}",
        readings.seen
    );
    Ok(())
}

// The events of the engine as resources (docs/design/commandes.md, amendment 32 point 18).

/// The topic of events the tests publish on.
const FINISHED: &str = "job.finished";
/// Another topic of events of the foundation.
const PROGRESS: &str = "job.progress";
/// A topic of events of the module `weather`, gone once the module is.
const CLOUDS: &str = "weather.cloud.formed";
/// The number of another reader of the topics in the engine (the interface): with it, the
/// topics of the tests keep their events.
const OTHER_READER: u32 = 999;

/// The resource of `topic`.
fn uri(topic: &str) -> String {
    format!("t3dd://events/{topic}")
}

/// What a host of the tests of the events shares with the test: the one sorter of its
/// registry, the publications, which wake a read that waits, the reads that watch, the
/// listings of the topics, and what the test does once a read is answered.
#[derive(Default)]
struct Published {
    sorter: Mutex<Option<t3dd_command::EventSorter>>,
    count: Mutex<u64>,
    woken: Condvar,
    /// The reads that watch all their topics at once (those that say how long they may wait,
    /// a client's read never does): when each came, and its topics.
    watched: Mutex<Vec<(Instant, Vec<String>)>>,
    /// One more read that watches came.
    watched_more: Condvar,
    /// The reads after a number without a wait: those the server makes of each topic apart,
    /// once a read of them all was refused (and a client's read of a page after a number):
    /// their topics.
    apart: Mutex<Vec<String>>,
    /// The calls of `event.list_topics`.
    topics_listed: AtomicUsize,
    /// The reads of the level of topics ([`Answered::Level`]).
    levels_read: AtomicUsize,
    /// Done once the first read of a kind is answered, before its answer goes back.
    after_first: Mutex<Option<(Answered, common::Work)>>,
    /// What that work gave, once it ran.
    ran: Mutex<Option<Result<(), String>>>,
    /// That work ran.
    ran_now: Condvar,
}

/// The read after whose first answer the host of the tests does what the test asked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Answered {
    /// A read of the level of topics (`newest`): the first read of a subscription, or a
    /// client's read of a resource without a number.
    Level,
    /// A read that watches all its topics at once, and brings events.
    Watch,
}

/// How a host of the tests answers a read of events that asks to wait.
#[derive(Clone, Copy, Debug)]
enum Waits {
    /// It waits, as a host that serves MCP does: until an event comes, or its time is past.
    Held,
    /// It answers at once, waiting for nothing (`event.read_wait_max_ms` at 0).
    AtOnce,
    /// It answers `pending` at once, as a gate does until it holds its calls.
    Pending,
}

/// A host over a real registry whose topics `FINISHED` and `PROGRESS` another reader keeps,
/// and whose read of events that asks to wait is answered as `waits` says.
#[derive(Clone)]
struct EventHost {
    inner: RegistryHost,
    published: Arc<Published>,
    waits: Waits,
}

impl EventHost {
    /// A server under `settings` over a registry of the foundation and of `present`, and its
    /// host.
    fn over(
        present: &[&str],
        settings: &McpSettings,
    ) -> Result<(McpServer, Self), Box<dyn std::error::Error>> {
        Self::answering(present, settings, Waits::Held)
    }

    /// A server under `settings` over a registry of the foundation and of `present`, and its
    /// host, which answers a read that asks to wait as `waits` says.
    fn answering(
        present: &[&str],
        settings: &McpSettings,
        waits: Waits,
    ) -> Result<(McpServer, Self), Box<dyn std::error::Error>> {
        let host = Self::new(present, settings, waits)?;
        Ok((
            McpServer::new(Box::new(host.clone()), settings.clone()),
            host,
        ))
    }

    /// A host over a registry of the foundation and of `present`, under `settings`, which
    /// answers a read that asks to wait as `waits` says.
    fn new(
        present: &[&str],
        settings: &McpSettings,
        waits: Waits,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let host = Self {
            inner: RegistryHost::new(registry(present, None)?, settings),
            published: Arc::default(),
            waits,
        };
        host.keep_topics()?;
        Ok(host)
    }

    /// A server under `settings` over a registry of the foundation whose topics nothing else in
    /// the engine reads, and its host: a topic keeps its events for the subscriptions of the
    /// engine this server holds, or keeps nothing.
    fn unread(settings: &McpSettings) -> Result<(McpServer, Self), Box<dyn std::error::Error>> {
        let host = Self {
            inner: RegistryHost::new(registry(&[], None)?, settings),
            published: Arc::default(),
            waits: Waits::Held,
        };
        *lock(&host.published.sorter) = host.inner.held().registry.event_sorter();
        Ok((
            McpServer::new(Box::new(host.clone()), settings.clone()),
            host,
        ))
    }

    /// How many subscriptions of the engine read `topic`.
    fn engine_subscribers(&self, topic: &str) -> Result<u32, String> {
        let held = self.inner.held();
        let id = held.registry.topic(topic).ok_or("a topic")?;
        Ok(held.registry.subscribers(id))
    }

    /// A step that waits until `count` subscriptions of the engine read `topic`: a fact, waited
    /// for at most `FACT_WAIT` (a subscription is given back out of the loop of the server).
    fn step_engine_holds(&self, topic: &'static str, count: u32) -> Step {
        let host = self.clone();
        Step::Do(Box::new(move || {
            until(
                &format!("{count} subscriptions of {topic} in the engine"),
                || host.engine_subscribers(topic) == Ok(count),
            )
        }))
    }

    /// Fills every place of `topic` in the engine with subscriptions of another reader, until
    /// the engine refuses one more (`event.max_subscriptions`): how many it took.
    fn fill(&self, topic: &str) -> Result<u32, String> {
        let held = self.inner.held();
        let id = held.registry.topic(topic).ok_or("a topic")?;
        for taken in 0..=u32::from(u16::MAX) {
            if held
                .registry
                .subscribe(t3dd_command::SourceId::live(OTHER_READER), &[id])
                .is_none()
            {
                return Ok(taken);
            }
        }
        Err(format!("{topic} has no bound of its subscriptions"))
    }

    /// Makes the topics of the tests that its registry has keep their events (another reader
    /// of them), and takes the sorter of that registry.
    fn keep_topics(&self) -> Result<(), String> {
        let held = self.inner.held();
        let topics: Vec<t3dd_command::TopicId> = [FINISHED, PROGRESS, CLOUDS]
            .iter()
            .filter_map(|name| held.registry.topic(name))
            .collect();
        held.registry
            .subscribe(t3dd_command::SourceId::live(OTHER_READER), &topics)
            .ok_or("another reader of the topics")?;
        *lock(&self.published.sorter) = held.registry.event_sorter();
        Ok(())
    }

    /// Reloads the registry as a hot reload does, with the foundation and `present`: a new
    /// generation, its events numbered from the start; its topics kept as before.
    fn reload(&self, present: &[&str]) -> Result<(), String> {
        reload_registry(&self.inner, present)?;
        self.keep_topics()
    }

    /// A step that reloads the registry with the foundation and `present`.
    fn step_reload(&self, present: &'static [&'static str]) -> Step {
        let host = self.clone();
        Step::Do(Box::new(move || host.reload(present)))
    }

    /// Publishes `count` events of `topic`, sorted: what a frame of the engine does.
    fn publish(&self, topic: &str, count: u64) -> Result<(), String> {
        {
            let held = self.inner.held();
            let topic = held.registry.topic(topic).ok_or("a topic")?;
            for word in 0..count {
                held.registry.emit(
                    topic,
                    t3dd_command::MAIN_TRACK,
                    t3dd_base::TickIndex(word),
                    t3dd_command::InvocationId::NONE,
                    [word; t3dd_command::EVENT_PAYLOAD_WORDS],
                );
            }
            let mut sorter = lock(&self.published.sorter);
            let sorter = sorter.as_mut().ok_or("the sorter of the registry")?;
            held.registry.sort_events(sorter);
        }
        *lock(&self.published.count) += 1;
        self.published.woken.notify_all();
        Ok(())
    }

    /// A step that publishes `count` events of `topic`.
    fn step_publish(&self, topic: &'static str, count: u64) -> Step {
        let host = self.clone();
        Step::Do(Box::new(move || host.publish(topic, count)))
    }

    /// The reads that watched `topic` so far, or every one with `None`.
    fn reads_of(&self, topic: Option<&str>) -> usize {
        reads_of(&lock(&self.published.watched), topic)
    }

    /// When each read that watched came, once `count` of them read `topic` (every one with
    /// `None`): a fact, waited for at most `FACT_WAIT`.
    fn await_reads(&self, topic: Option<&str>, count: usize) -> Result<Vec<Instant>, String> {
        let watched = lock(&self.published.watched);
        let (watched, _timeout) = self
            .published
            .watched_more
            .wait_timeout_while(watched, FACT_WAIT, |watched| {
                reads_of(watched, topic) < count
            })
            .unwrap_or_else(PoisonError::into_inner);
        let seen = reads_of(&watched, topic);
        if seen < count {
            return Err(format!("{seen} reads that watch {topic:?}, not {count}"));
        }
        Ok(watched.iter().map(|(came, _)| *came).collect())
    }

    /// A step that waits for `more` reads that watch `topic` after the step, the first of them
    /// ended: a read that watches made after what the steps before did.
    fn step_reads_after(&self, topic: &'static str, more: usize) -> Step {
        let host = self.clone();
        Step::Do(Box::new(move || {
            let seen = host.reads_of(Some(topic));
            host.await_reads(Some(topic), seen + more).map(drop)
        }))
    }

    /// How many times the topics were listed (`event.list_topics`).
    fn topics_listed(&self) -> usize {
        self.published.topics_listed.load(Ordering::Acquire)
    }

    /// How many reads of the level of topics came.
    #[cfg(feature = "rmcp")]
    fn levels_read(&self) -> usize {
        self.published.levels_read.load(Ordering::Acquire)
    }

    /// Does `work` once the first read of the kind `answered` is answered, before its answer
    /// goes back: the answer is of the registry before; its failure is kept
    /// ([`EventHost::after_first_failed`]).
    fn after_first(
        &self,
        answered: Answered,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        *lock(&self.published.after_first) = Some((answered, Box::new(work)));
    }

    /// Why the work done after a first answer failed, when it did.
    fn after_first_failed(&self) -> Option<String> {
        lock(&self.published.ran).clone().and_then(Result::err)
    }

    /// A step that waits until the work done after a first answer ran: a fact, waited for at
    /// most `FACT_WAIT`.
    fn step_after_first(&self) -> Step {
        let host = self.clone();
        Step::Do(Box::new(move || {
            let ran = lock(&host.published.ran);
            let (ran, _timeout) = host
                .published
                .ran_now
                .wait_timeout_while(ran, FACT_WAIT, |ran| ran.is_none())
                .unwrap_or_else(PoisonError::into_inner);
            ran.clone()
                .unwrap_or_else(|| Err("the work after a first answer".to_owned()))
        }))
    }

    /// The reads that watched `topic` apart so far.
    fn apart_reads_of(&self, topic: &str) -> usize {
        lock(&self.published.apart)
            .iter()
            .filter(|read| *read == topic)
            .count()
    }

    /// The answer of `call` ([`McpHost::call`]), of what it is: a read of the level, a read
    /// that watches, or another call.
    fn answer(&self, call: &HostCall<'_>, mut args: Value, kind: Option<Answered>) -> Vec<u8> {
        let Some(Answered::Watch) = kind else {
            return self.inner.call(call);
        };
        let wait = args["wait_ms"].as_u64().unwrap_or_default();
        {
            let topics = args["topics"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|topic| topic.as_str().map(str::to_owned))
                .collect();
            lock(&self.published.watched).push((Instant::now(), topics));
            self.published.watched_more.notify_all();
        }
        if wait == 0 {
            return self.inner.call(call);
        }
        args["wait_ms"] = Value::from(0);
        let now = args.to_string();
        match self.waits {
            Waits::Held => {}
            Waits::AtOnce => return self.inner.call(&HostCall::new(call.name, &now)),
            Waits::Pending => return br#"{"status": "pending", "result": null}"#.to_vec(),
        }
        let until = Instant::now() + Duration::from_millis(wait);
        loop {
            let seen = *lock(&self.published.count);
            let answer = self.inner.call(&HostCall::new(call.name, &now));
            let page: Value = serde_json::from_slice(&answer).unwrap_or_default();
            let found = |key: &str| {
                page["result"][key]
                    .as_array()
                    .is_some_and(|found| !found.is_empty())
            };
            let left = until.saturating_duration_since(Instant::now());
            if found("events") || found("gaps") || left.is_zero() {
                return answer;
            }
            let count = lock(&self.published.count);
            let _woken = self
                .published
                .woken
                .wait_timeout_while(count, left, |count| *count == seen);
        }
    }
}

/// Of the reads that watched, `watched`, how many read `topic` (every one with `None`).
fn reads_of(watched: &[(Instant, Vec<String>)], topic: Option<&str>) -> usize {
    watched
        .iter()
        .filter(|(_, topics)| topic.is_none_or(|topic| topics.iter().any(|read| read == topic)))
        .count()
}

/// `mutex`, a poisoned lock taken as it is.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl McpHost for EventHost {
    fn generation(&self) -> u64 {
        self.inner.generation()
    }

    fn catalog(&self) -> Vec<u8> {
        self.inner.catalog()
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        if call.name == "event.list_topics" {
            self.published.topics_listed.fetch_add(1, Ordering::AcqRel);
        }
        let args: Value = serde_json::from_str(call.args).unwrap_or_default();
        // A read that watches says how long it may wait, even 0; a read of a client never does,
        // nor one the server makes of each topic apart.
        let kind = match (call.name, args.get("wait_ms")) {
            ("event.read", _) if args["newest"] == true => Some(Answered::Level),
            ("event.read", Some(_)) => Some(Answered::Watch),
            _ => None,
        };
        if kind == Some(Answered::Level) {
            self.published.levels_read.fetch_add(1, Ordering::AcqRel);
        }
        if call.name == "event.read" && kind.is_none() {
            let topics = args["topics"].as_array().into_iter().flatten();
            lock(&self.published.apart)
                .extend(topics.filter_map(|topic| topic.as_str().map(str::to_owned)));
        }
        let answer = self.answer(call, args, kind);
        let brought = || {
            serde_json::from_slice::<Value>(&answer).is_ok_and(|page| {
                page["result"]["events"]
                    .as_array()
                    .is_some_and(|events| !events.is_empty())
            })
        };
        let work = {
            let mut after_first = lock(&self.published.after_first);
            match after_first.take() {
                Some((Answered::Level, work)) if kind == Some(Answered::Level) => Some(work),
                Some((Answered::Watch, work)) if kind == Some(Answered::Watch) && brought() => {
                    Some(work)
                }
                waiting => {
                    *after_first = waiting;
                    None
                }
            }
        };
        if let Some(work) = work {
            *lock(&self.published.ran) = Some(work());
            self.published.ran_now.notify_all();
        }
        answer
    }
}

/// Settings whose read that watches waits the least its declaration admits.
fn watching_settings() -> Result<McpSettings, Box<dyn std::error::Error>> {
    Ok(McpSettings::default().with_event_watch_ms(least_u32(McpSettings::EVENT_WATCH_MS)?)?)
}

/// The request `subscriptions/listen` of `id` (a number or a text) for `uris`, with the
/// members `more` of its filter.
fn listen(id: Value, uris: &[String], more: Value) -> Value {
    let notifications = extended(json!({"resourceSubscriptions": uris}), more);
    json!({"jsonrpc": "2.0", "id": id, "method": "subscriptions/listen",
           "params": {"notifications": notifications, "_meta": meta_latest()}})
}

/// The handshake of the revision `2025-11-25`.
fn initialize() -> Value {
    request(
        1,
        "initialize",
        json!({"protocolVersion": "2025-11-25",
               "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}),
    )
}

/// `params`, of the revision `2026-07-28` when `latest`.
fn at_revision(mut params: Value, latest: bool) -> Value {
    if latest {
        params["_meta"] = meta_latest();
    }
    params
}

/// The request `method` (`resources/subscribe`, `resources/unsubscribe`) of `uri`.
fn on_resource(id: u64, method: &str, uri: &str) -> Value {
    request(id, method, json!({"uri": uri}))
}

/// The request `resources/read` of `uri`, of the revision `2026-07-28` when `latest`.
fn read_resource(id: u64, uri: &str, latest: bool) -> Value {
    request(
        id,
        "resources/read",
        at_revision(json!({"uri": uri}), latest),
    )
}

/// The key of `_meta` that names the stream of a message.
const STREAM_ID: &str = "io.modelcontextprotocol/subscriptionId";

/// The stream a notification names.
fn stream_of(line: &Value) -> &Value {
    &line["params"]["_meta"][STREAM_ID]
}

/// The hints of cache a result carries at `2026-07-28` alone.
const CACHE_HINTS: [&str; 3] = ["resultType", "ttlMs", "cacheScope"];

/// The page of `event.read` the result `result` of `resources/read` carries as its text.
fn page_of(result: &Value) -> Result<Value, Box<dyn std::error::Error>> {
    let text = result["contents"][0]["text"].as_str().ok_or("a text")?;
    Ok(serde_json::from_str(text)?)
}

/// The least value `setting`, a setting of `mcp.*` of 32 bits without a sign, admits.
fn least_u32(setting: SettingRef) -> Result<u32, Box<dyn std::error::Error>> {
    Ok(u32::try_from(least_unsigned(setting)?)?)
}

/// The notifications `method` among `lines`.
fn notices<'a>(lines: &'a [Vec<Value>], method: &str) -> Vec<&'a Value> {
    lines
        .iter()
        .flatten()
        .filter(|line| line["method"] == method)
        .collect()
}

/// The resource `uri` whose resource is among those of `listed`, an answer of
/// `resources/list`.
fn listed_resource<'a>(listed: &'a Value, uri: &str) -> Option<&'a Value> {
    listed["result"]["resources"]
        .as_array()?
        .iter()
        .find(|resource| resource["uri"] == uri)
}

#[test]
fn events_listed_as_resources() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        for latest in [true, false] {
            let (server, host) = EventHost::over(&[], &settings)?;
            let meta = |params: Value| at_revision(params, latest);
            let mut script = Vec::new();
            if !latest {
                script.push(Step::Send(initialize()));
            }
            script.extend([
                Step::Send(request(2, "resources/list", meta(json!({})))),
                Step::Send(request(3, "resources/templates/list", meta(json!({})))),
                host.step_publish(FINISHED, 2),
                Step::Send(read_resource(4, &uri(FINISHED), latest)),
                // Listed once: the pages kept, the host not called again.
                Step::Send(request(5, "resources/list", meta(json!({})))),
            ]);
            let offset = usize::from(!latest);
            let lines = steps(served, server, script)?;
            assert_eq!(
                host.topics_listed(),
                1,
                "{served:?}: the topics listed once"
            );
            let listed = answer_of(&lines[offset])?;
            let resource = listed_resource(listed, &uri(FINISHED))
                .ok_or_else(|| format!("{served:?}: the resource of a topic: {listed}"))?;
            assert_eq!(resource["name"], FINISHED);
            assert_eq!(resource["mimeType"], "application/json");
            let templates = &answer_of(&lines[offset + 1])?["result"];
            assert_eq!(templates["resourceTemplates"], json!([]), "{templates}");
            let read = &answer_of(&lines[offset + 3])?["result"];
            let contents = &read["contents"][0];
            assert_eq!(contents["uri"], uri(FINISHED), "{served:?}: {read}");
            assert_eq!(contents["mimeType"], "application/json");
            let page = page_of(read)?;
            assert_eq!(page["events"].as_array().map(Vec::len), Some(2), "{page}");
            // The form of a result follows the revision of its request.
            for result in [&listed["result"], templates, read] {
                if latest {
                    assert_eq!(result["resultType"], "complete", "{served:?}: {result}");
                    assert_eq!(result["cacheScope"], "private", "{result}");
                    assert!(result["ttlMs"].is_u64(), "{result}");
                } else {
                    for key in CACHE_HINTS {
                        assert!(result.get(key).is_none(), "{served:?}: {key}: {result}");
                    }
                }
            }
            if latest {
                assert_eq!(read["ttlMs"], settings.event_read_ttl_ms());
                assert_eq!(listed["result"]["ttlMs"], settings.list_ttl_ms());
            }
            assert_eq!(
                answer_of(&lines[offset + 4])?["result"],
                listed["result"],
                "{served:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn resources_announced_and_subscribed_by_stream_alone() -> Outcome {
    let settings = watching_settings()?;
    let subscribed = json!({"subscribe": true, "listChanged": true});
    for served in BOTH {
        let (server, _host) = EventHost::over(&[], &settings)?;
        let lines = session(
            served,
            server,
            &[
                initialize(),
                request(2, "server/discover", json!({"_meta": meta_latest()})),
            ],
        )?;
        assert_eq!(
            answer_of(&lines[0])?["result"]["capabilities"]["resources"],
            subscribed,
            "{served:?}"
        );
        assert_eq!(
            answer_of(&lines[1])?["result"]["capabilities"]["resources"],
            subscribed,
            "{served:?}"
        );
    }
    // Over HTTP, which opens no stream: the resources are listed and read, never subscribed to.
    let (mut server, host) = EventHost::over(&[], &settings)?;
    host.publish(FINISHED, 1)?;
    let reply = |server: &mut McpServer, body: Value| -> Result<Value, serde_json::Error> {
        let body = body.to_string();
        let reply = answered_http(answer_http(server, &post(body.as_bytes())), server);
        serde_json::from_slice(&reply.body)
    };
    let discovered = reply(
        &mut server,
        request(1, "server/discover", json!({"_meta": meta_latest()})),
    )?;
    assert_eq!(discovered["result"]["capabilities"]["resources"], json!({}));
    let initialized = reply(&mut server, initialize())?;
    assert_eq!(
        initialized["result"]["capabilities"]["resources"],
        json!({}),
        "{initialized}"
    );
    let read = reply(&mut server, read_resource(2, &uri(FINISHED), true))?;
    assert_eq!(
        read["result"]["contents"][0]["uri"],
        uri(FINISHED),
        "{read}"
    );
    for stream in [
        listen(json!(3), &[uri(FINISHED)], json!({})),
        on_resource(4, "resources/subscribe", &uri(FINISHED)),
        on_resource(5, "resources/unsubscribe", &uri(FINISHED)),
    ] {
        let refused = reply(&mut server, stream)?;
        assert_eq!(refused["error"]["code"], -32601, "{refused}");
    }
    Ok(())
}

#[test]
fn resource_update_notified_on_both_revisions() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        // 2026-07-28: a stream, each message naming it.
        let (server, host) = EventHost::over(&[], &settings)?;
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(7), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                host.step_publish(FINISHED, 1),
                Step::Await(1),
            ],
        )?;
        let updated = &lines[3][0];
        assert_eq!(
            updated["method"], "notifications/resources/updated",
            "{served:?}"
        );
        assert_eq!(updated["params"]["uri"], uri(FINISHED));
        assert_eq!(stream_of(updated), 7, "{updated}");
        // 2025-11-25: `resources/subscribe`, answered, then told; what its topic held before
        // is no news to it: the first told is the other topic, published after.
        let (server, host) = EventHost::over(&[], &settings)?;
        let lines = steps(
            served,
            server,
            vec![
                host.step_publish(FINISHED, 1),
                Step::Send(initialize()),
                Step::Send(on_resource(2, "resources/subscribe", &uri(FINISHED))),
                Step::Send(on_resource(3, "resources/subscribe", &uri(PROGRESS))),
                host.step_publish(PROGRESS, 1),
                Step::Await(1),
            ],
        )?;
        assert_eq!(answer_of(&lines[2])?["result"], json!({}), "{served:?}");
        let updated = &lines[5][0];
        assert_eq!(
            updated["method"], "notifications/resources/updated",
            "{served:?}"
        );
        assert_eq!(
            updated["params"],
            json!({"uri": uri(PROGRESS)}),
            "{updated}"
        );
        assert_eq!(
            updates_of(&lines, &uri(FINISHED)),
            0,
            "{served:?}: {lines:?}"
        );
    }
    Ok(())
}

#[test]
fn listen_acknowledged_first_with_its_id() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        for id in [json!("listen-1"), json!(4)] {
            let (server, host) = EventHost::over(&[], &settings)?;
            let asked = [
                uri(FINISHED),
                uri("nowhere.topic"),
                "file:///x".to_owned(),
                uri(PROGRESS),
            ];
            let more = json!({"resourcesListChanged": true, "promptsListChanged": true});
            let lines = steps(
                served,
                server,
                vec![
                    host.step_publish(FINISHED, 1),
                    Step::Post(listen(id.clone(), &asked, more)),
                    Step::Await(1),
                    // The other topic, published after: the first told, the event before the
                    // acknowledgment being no news.
                    host.step_publish(PROGRESS, 1),
                    Step::Await(1),
                ],
            )?;
            let first = &lines[2][0];
            assert_eq!(
                first["method"], "notifications/subscriptions/acknowledged",
                "{served:?}: {first}"
            );
            // The identifier of the request, as it was given; only what is honoured.
            assert_eq!(stream_of(first), &id);
            assert_eq!(
                first["params"]["notifications"],
                json!({"resourceSubscriptions": [uri(FINISHED), uri(PROGRESS)],
                       "resourcesListChanged": true}),
                "{served:?}"
            );
            assert_eq!(
                lines[4][0]["params"]["uri"],
                uri(PROGRESS),
                "{served:?}: {lines:?}"
            );
            // The event before the acknowledgment is no news to the stream; its end answers it.
            let last = lines.last().ok_or("the end")?;
            assert_eq!(
                updates_of(&lines, &uri(FINISHED)),
                0,
                "{served:?}: {lines:?}"
            );
            let end = answer_to(last, &id)?;
            assert_eq!(end["result"]["resultType"], "complete", "{served:?}: {end}");
            assert_eq!(end["result"]["_meta"][STREAM_ID], id);
        }
    }
    Ok(())
}

#[test]
fn only_asked_notifications_are_sent() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::over(&[], &settings)?;
        let lines = steps(
            served,
            server,
            vec![
                // One stream of an update, one of a changed list.
                Step::Post(listen(json!(1), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                Step::Post(listen(json!(2), &[], json!({"resourcesListChanged": true}))),
                Step::Await(1),
                host.step_publish(FINISHED, 1),
                Step::Await(1),
                // Read: its topic watched again, which keeps a read of the host going.
                Step::Send(read_resource(3, &uri(FINISHED), true)),
                // The catalogue frozen again: the list of resources may have changed, and so
                // did that of the tools, which no stream asked.
                host.step_reload(&["garden"]),
                Step::Await(1),
            ],
        )?;
        let updated = &lines[5][0];
        assert_eq!(
            updated["method"], "notifications/resources/updated",
            "{served:?}"
        );
        assert_eq!(updated["params"]["uri"], uri(FINISHED));
        assert_eq!(stream_of(updated), 1);
        let changed = &lines[8][0];
        assert_eq!(
            changed["method"], "notifications/resources/list_changed",
            "{served:?}: {changed}"
        );
        assert_eq!(stream_of(changed), 2);
        // Nothing else, to either stream, up to their end.
        let told: Vec<&Value> = lines
            .iter()
            .flatten()
            .filter(|line| line["method"].is_string())
            .filter(|line| line["method"] != "notifications/subscriptions/acknowledged")
            .collect();
        assert_eq!(told.len(), 2, "{served:?}: {told:?}");
    }
    Ok(())
}

#[test]
fn unknown_resource_code_follows_the_revision() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, _host) = EventHost::over(&[], &settings)?;
        let unknown = [uri("nowhere.topic"), "file:///x".to_owned()];
        let lines = session(
            served,
            server,
            &[
                read_resource(1, &unknown[0], true),
                read_resource(2, &unknown[1], true),
                initialize(),
                read_resource(4, &unknown[0], false),
                read_resource(5, &unknown[1], false),
                on_resource(6, "resources/subscribe", &unknown[0]),
            ],
        )?;
        for (rank, code) in [
            (0, -32602),
            (1, -32602),
            (3, -32002),
            (4, -32002),
            (5, -32002),
        ] {
            let answer = answer_of(&lines[rank])?;
            assert_eq!(answer["error"]["code"], code, "{served:?}: {answer}");
            assert!(
                answer.get("result").is_none(),
                "never an empty contents: {answer}"
            );
        }
    }
    Ok(())
}

/// The notifications `resources/updated` of `uri` among `lines`.
fn updates_of(lines: &[Vec<Value>], uri: &str) -> usize {
    notices(lines, "notifications/resources/updated")
        .iter()
        .filter(|line| line["params"]["uri"] == uri)
        .count()
}

#[test]
fn busy_subject_keeps_one_pending_update() -> Outcome {
    let settings = watching_settings()?;
    // A topic that publishes a thousand times between two reads.
    let busy = 1_000;
    for served in BOTH {
        let (server, host) = EventHost::over(&[], &settings)?;
        let told_after = Arc::new(Mutex::new(0));
        let (counting, kept) = (host.clone(), Arc::clone(&told_after));
        let (checking, known) = (host.clone(), Arc::clone(&told_after));
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED), uri(PROGRESS)], json!({}))),
                Step::Await(1),
                host.step_publish(FINISHED, busy),
                Step::Await(1),
                // Told once: the topic is no longer read while its client has not read it.
                Step::Do(Box::new(move || {
                    *lock(&kept) = counting.reads_of(Some(FINISHED));
                    Ok(())
                })),
                host.step_publish(FINISHED, busy),
                host.step_publish(FINISHED, busy),
                // The other topic, published after: its notification says that a read that
                // watches came after those publications.
                host.step_publish(PROGRESS, 1),
                Step::Await(1),
                Step::Do(Box::new(move || {
                    let (told, now) = (*lock(&known), checking.reads_of(Some(FINISHED)));
                    if now == told {
                        Ok(())
                    } else {
                        Err(format!(
                            "a topic told and not read was read again: {told}, {now}"
                        ))
                    }
                })),
                // Read, all it kept: told again for what comes after alone. The other topic,
                // read and published again, is told first: nothing of the first came between.
                Step::Send(read_resource(2, &uri(FINISHED), true)),
                Step::Send(read_resource(3, &uri(PROGRESS), true)),
                host.step_publish(PROGRESS, 1),
                Step::Await(1),
                host.step_publish(FINISHED, 1),
                Step::Await(1),
            ],
        )?;
        assert_eq!(
            lines[13][0]["params"]["uri"],
            uri(PROGRESS),
            "{served:?}: {lines:?}"
        );
        assert_eq!(
            (
                updates_of(&lines, &uri(FINISHED)),
                updates_of(&lines, &uri(PROGRESS))
            ),
            (2, 2),
            "{served:?}: {lines:?}"
        );
        assert!(*lock(&told_after) > 0);
    }
    Ok(())
}

/// What a ring keeps by default, far more than a page of a read.
fn ring_capacity() -> u64 {
    u64::from(t3dd_command::settings::defaults::EVENT_RING_CAPACITY)
}

#[test]
fn rereading_a_full_topic_notifies_nothing_new() -> Outcome {
    let settings = watching_settings()?;
    // A ring full, and one more, each sorted before its queue fills: nothing lost.
    let full = ring_capacity() + 1;
    for served in BOTH {
        let (server, host) = EventHost::over(&[], &settings)?;
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                host.step_publish(FINISHED, ring_capacity()),
                host.step_publish(FINISHED, 1),
                Step::Await(1),
                // Read three times, nothing published: nothing new to tell, even once the topic
                // was watched again twice after.
                Step::Send(read_resource(2, &uri(FINISHED), true)),
                Step::Send(read_resource(3, &uri(FINISHED), true)),
                Step::Send(read_resource(4, &uri(FINISHED), true)),
                host.step_reads_after(FINISHED, 2),
                Step::Send(request(5, "ping", json!({}))),
                // Then one event: told once.
                host.step_publish(FINISHED, 1),
                Step::Await(1),
            ],
        )?;
        assert_eq!(
            updates_of(&lines[..=9], &uri(FINISHED)),
            1,
            "{served:?}: {lines:?}"
        );
        assert_eq!(
            updates_of(&lines, &uri(FINISHED)),
            2,
            "{served:?}: {lines:?}"
        );
        // A read of the resource gives the newest events its topic keeps, the last one its level.
        let page = page_of(&answer_of(&lines[5])?["result"])?;
        let events = page["events"].as_array().ok_or("events")?;
        let newest = events.last().ok_or("an event")?;
        assert_eq!(
            newest["seq"].to_string().trim_matches('"'),
            page["last"].to_string(),
            "{page}"
        );
        // The last published, the newest of all: never the oldest the ring keeps.
        assert_eq!(newest["seq"], full.to_string(), "{served:?}: {newest}");
    }
    Ok(())
}

#[test]
fn a_gap_is_told_of_the_topic_the_engine_names() -> Outcome {
    let settings = watching_settings()?;
    let limit = u64::from(t3dd_command::settings::defaults::EVENT_READ_LIMIT);
    for served in BOTH {
        let (server, host) = EventHost::over(&[], &settings)?;
        // Once the stream knows its level (0), before any read that watches: a page of events
        // of one topic, then the ring of the other overflown, each sorted before its queue
        // fills. The first read that watches holds only events of the first, and the gap of
        // the other, as `event.read` writes it.
        let publishing = host.clone();
        host.after_first(Answered::Level, move || {
            publishing.publish(PROGRESS, limit)?;
            publishing.publish(FINISHED, ring_capacity())?;
            publishing.publish(FINISHED, ring_capacity())
        });
        let counting = host.clone();
        steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED), uri(PROGRESS)], json!({}))),
                Step::Await(1),
                Step::Await(2),
                // Both told by that one read: the gap is of the topic it names.
                Step::Do(Box::new(move || match counting.reads_of(Some(FINISHED)) {
                    1 => Ok(()),
                    reads => Err(format!("{reads} reads before the gap was told")),
                })),
            ],
        )?;
        assert_eq!(host.after_first_failed(), None, "{served:?}");
    }
    Ok(())
}

#[test]
fn a_gap_of_a_read_topic_notifies_nothing() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::over(&[], &settings)?;
        let lines = steps(
            served,
            server,
            vec![
                // Two topics: one past a full ring (a ring, then one more, each sorted before
                // its queue fills), then read by the client; the other calm, known from further
                // back, so that the read that watches reads both from there.
                Step::Post(listen(json!(1), &[uri(FINISHED), uri(PROGRESS)], json!({}))),
                Step::Await(1),
                host.step_publish(FINISHED, ring_capacity()),
                host.step_publish(FINISHED, 1),
                Step::Await(1),
                // Told, it is no longer read; the other is read on, its number held where the
                // first read left it; the first publishes again, twice its ring, which lets go
                // past there.
                host.step_reads_after(PROGRESS, 2),
                host.step_publish(FINISHED, ring_capacity()),
                host.step_publish(FINISHED, ring_capacity()),
                Step::Send(read_resource(2, &uri(FINISHED), true)),
                // A read that covers the first again, from the number of the other: it meets the
                // gap of the first, which its client read.
                host.step_reads_after(FINISHED, 1),
                // The next told is the other.
                host.step_publish(PROGRESS, 1),
                Step::Await(1),
                host.step_publish(FINISHED, 1),
                Step::Await(1),
            ],
        )?;
        assert_eq!(
            lines[11][0]["params"]["uri"],
            uri(PROGRESS),
            "{served:?}: {lines:?}"
        );
        assert_eq!(
            (
                updates_of(&lines, &uri(FINISHED)),
                updates_of(&lines, &uri(PROGRESS))
            ),
            (2, 1),
            "{served:?}: {lines:?}"
        );
    }
    Ok(())
}

#[test]
fn an_idle_watch_reads_once_per_period() -> Outcome {
    let settings = watching_settings()?;
    let period = Duration::from_millis(u64::from(settings.event_watch_ms()));
    // Enough reads that a loop which never waits makes them within one period.
    let reads = 5;
    for (served, waits) in BOTH
        .into_iter()
        .flat_map(|served| [(served, Waits::AtOnce), (served, Waits::Pending)])
    {
        let (server, host) = EventHost::answering(&[], &settings, waits)?;
        let came = Arc::new(Mutex::new(Vec::new()));
        let (counted, seen) = (host.clone(), Arc::clone(&came));
        steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                Step::Do(Box::new(move || {
                    *lock(&seen) = counted.await_reads(None, reads)?;
                    Ok(())
                })),
            ],
        )?;
        let came = lock(&came).clone();
        let (Some(first), Some(last)) = (came.first(), came.last()) else {
            return Err("reads that watch".into());
        };
        // Over the periods from the first read to the last, at most two reads more than
        // periods (a count, never a time a read took): one for the read that starts the span,
        // one for a thread set aside between the start of a period and its read. A loop that
        // never waits makes its reads within one period, and is still over.
        let span = last.duration_since(*first);
        let periods = span.as_nanos().div_ceil(period.as_nanos());
        let slack = 2;
        assert!(
            u128::try_from(came.len())? <= periods + slack,
            "{served:?}, {waits:?}: {} reads over {span:?}, a period of {period:?}",
            came.len()
        );
    }
    Ok(())
}

#[test]
fn a_listener_is_told_without_asking() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::answering(&[], &settings, Waits::Pending)?;
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                host.step_publish(FINISHED, 1),
                // No request of the client meanwhile: the stream alone.
                Step::Await(1),
            ],
        )?;
        let updated = &lines[3][0];
        assert_eq!(
            updated["method"], "notifications/resources/updated",
            "{served:?}: {updated}"
        );
        assert_eq!(updated["params"]["uri"], uri(FINISHED));
    }
    Ok(())
}

#[test]
fn the_acknowledgement_is_first_on_both_servers() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::over(&[], &settings)?;
        // The catalogue frozen again while the stream reads the level of its topics.
        let reloading = host.clone();
        host.after_first(Answered::Level, move || reloading.reload(&["garden"]));
        let asked = json!({"resourcesListChanged": true, "toolsListChanged": true});
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED)], asked)),
                // Its acknowledgment, and the change of both lists.
                Step::Await(3),
            ],
        )?;
        assert_eq!(host.after_first_failed(), None, "{served:?}");
        let stream: Vec<&str> = lines
            .iter()
            .flatten()
            .filter(|line| stream_of(line) == 1)
            .filter_map(|line| line["method"].as_str())
            .collect();
        assert_eq!(
            stream.first().copied(),
            Some("notifications/subscriptions/acknowledged"),
            "{served:?}: {stream:?}"
        );
        let mut told = stream[1..].to_vec();
        told.sort_unstable();
        assert_eq!(
            told,
            [
                "notifications/resources/list_changed",
                "notifications/tools/list_changed"
            ],
            "{served:?}: {stream:?}"
        );
    }
    Ok(())
}

#[test]
fn subscriptions_bounded_by_their_settings() -> Outcome {
    let settings = watching_settings()?
        .with_open_subscriptions(least_u32(McpSettings::OPEN_SUBSCRIPTIONS)?)?
        .with_subscription_uris(least_u32(McpSettings::SUBSCRIPTION_URIS)?)?;
    let past = |answer: &Value, setting: &str| {
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
        assert_eq!(answer["error"]["data"]["code"], "command.limit_exceeded");
        assert_eq!(answer["error"]["data"]["setting"], setting, "{answer}");
    };
    for served in BOTH {
        let (server, _host) = EventHost::over(&[], &settings)?;
        let lines = steps(
            served,
            server,
            vec![
                // More resources than one subscription names.
                Step::Send(listen(json!(1), &[uri(FINISHED), uri(PROGRESS)], json!({}))),
                Step::Post(listen(json!(2), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                // More subscriptions than a connection holds open.
                Step::Send(listen(json!(3), &[uri(PROGRESS)], json!({}))),
            ],
        )?;
        past(answer_of(&lines[0])?, "mcp.subscription_uris");
        past(answer_of(&lines[3])?, "mcp.open_subscriptions");
        // At 2025-11-25, the subscriptions of `resources/subscribe` together.
        let (server, _host) = EventHost::over(&[], &settings)?;
        let lines = session(
            served,
            server,
            &[
                initialize(),
                on_resource(2, "resources/subscribe", &uri(FINISHED)),
                on_resource(3, "resources/subscribe", &uri(FINISHED)),
                on_resource(4, "resources/subscribe", &uri(PROGRESS)),
            ],
        )?;
        assert_eq!(answer_of(&lines[2])?["result"], json!({}), "{served:?}");
        past(answer_of(&lines[3])?, "mcp.subscription_uris");
    }
    Ok(())
}

#[test]
fn closed_subscription_keeps_nothing() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        // Before any session of `rmcp`, and in one (a call of `2026-07-28` opens it).
        for session in [false, true] {
            let (server, host) = EventHost::over(&[], &settings)?;
            let mut script = Vec::new();
            if session {
                script.push(Step::Send(call_latest(9, "session.info", json!({}))));
            }
            script.extend([
                Step::Post(listen(json!(1), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                // Another stream, whose notification says that a read that watches came after.
                Step::Post(listen(json!(2), &[uri(PROGRESS)], json!({}))),
                Step::Await(1),
                // Cancelled by its client: no answer, nothing told after.
                Step::Post(cancel(1)),
                Step::Send(request(3, "ping", json!({}))),
                host.step_publish(FINISHED, 1),
                host.step_publish(PROGRESS, 1),
                Step::Await(1),
            ]);
            let lines = steps(served, server, script)?;
            let last = lines.last().ok_or("the end")?;
            assert!(answer_to(last, &json!(1)).is_err(), "{served:?}: {last:?}");
            assert_eq!(
                (
                    updates_of(&lines, &uri(FINISHED)),
                    updates_of(&lines, &uri(PROGRESS))
                ),
                (0, 1),
                "{served:?}: {session}: {lines:?}"
            );
        }
        // At 2025-11-25: unsubscribed, nothing told.
        let (server, host) = EventHost::over(&[], &settings)?;
        let lines = steps(
            served,
            server,
            vec![
                Step::Send(initialize()),
                Step::Send(on_resource(2, "resources/subscribe", &uri(FINISHED))),
                Step::Send(on_resource(3, "resources/subscribe", &uri(PROGRESS))),
                Step::Send(on_resource(4, "resources/unsubscribe", &uri(FINISHED))),
                host.step_publish(FINISHED, 1),
                host.step_publish(PROGRESS, 1),
                Step::Await(1),
            ],
        )?;
        assert_eq!(answer_of(&lines[3])?["result"], json!({}), "{served:?}");
        assert_eq!(
            (
                updates_of(&lines, &uri(FINISHED)),
                updates_of(&lines, &uri(PROGRESS))
            ),
            (0, 1),
            "{served:?}: {lines:?}"
        );
    }
    Ok(())
}

// The subscriptions the server holds in the engine for its own reading (docs/design/commandes.md,
// amendment 36 point 2): one a topic followed, whatever the number of subscriptions that name
// it, given back once none does, and at the end of the server.

/// A topic a client subscribes to keeps its events, though nothing else in the engine reads it:
/// the server holds one subscription of the engine for it (`event.subscribe`, on a connection of
/// `observe`, the scopes of MCP by default), on both revisions and both servers. A resource
/// only read takes none, and reads empty. Fault posed: no subscription of the engine → the topic
/// keeps nothing, and its resource reads empty once subscribed to.
#[test]
fn a_subscribed_subject_keeps_its_events() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        for latest in [true, false] {
            let (server, host) = EventHost::unread(&settings)?;
            let mut script = Vec::new();
            if !latest {
                script.push(Step::Send(initialize()));
            }
            script.extend([
                host.step_publish(FINISHED, 1),
                // Read alone: nothing kept, nothing taken in the engine.
                Step::Send(read_resource(2, &uri(FINISHED), latest)),
                host.step_engine_holds(FINISHED, 0),
            ]);
            if latest {
                script.extend([
                    Step::Post(listen(json!(3), &[uri(FINISHED)], json!({}))),
                    Step::Await(1),
                ]);
            } else {
                script.push(Step::Send(on_resource(
                    3,
                    "resources/subscribe",
                    &uri(FINISHED),
                )));
            }
            script.extend([
                host.step_engine_holds(FINISHED, 1),
                host.step_publish(FINISHED, 2),
                Step::Send(read_resource(4, &uri(FINISHED), latest)),
            ]);
            let first = usize::from(!latest) + 1;
            let lines = steps(served, server, script)?;
            let alone = page_of(&answer_of(&lines[first])?["result"])?;
            assert_eq!(alone["events"], json!([]), "{served:?}: {alone}");
            let read = lines.len().checked_sub(2).ok_or("the last read")?;
            let kept = page_of(&answer_of(&lines[read])?["result"])?;
            assert_eq!(
                kept["events"].as_array().map(Vec::len),
                Some(2),
                "{served:?}: {latest}: {kept}"
            );
            // The server ended: its subscription of the engine is given back.
            assert_eq!(
                host.engine_subscribers(FINISHED)?,
                0,
                "{served:?}: {latest}"
            );
        }
    }
    Ok(())
}

/// One subscription of the engine a topic, whatever the number of subscriptions of the clients
/// that name it: given back when the last one ends, by its cancellation or by
/// `resources/unsubscribe`, once; a subscription ended twice gives nothing back twice; what is
/// still held is given back at the end of the server. Fault posed: no subscription given back →
/// the topic keeps its events in the engine for no one, until the connection ends.
#[test]
fn the_last_unsubscribe_returns_the_engine_subscription() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        // 2026-07-28: two streams name one topic.
        let (server, host) = EventHost::unread(&settings)?;
        steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                Step::Post(listen(json!(2), &[uri(FINISHED), uri(PROGRESS)], json!({}))),
                Step::Await(1),
                host.step_engine_holds(FINISHED, 1),
                host.step_engine_holds(PROGRESS, 1),
                Step::Post(cancel(1)),
                Step::Send(request(3, "ping", json!({}))),
                host.step_engine_holds(FINISHED, 1),
                Step::Post(cancel(2)),
                Step::Send(request(4, "ping", json!({}))),
                host.step_engine_holds(FINISHED, 0),
                host.step_engine_holds(PROGRESS, 0),
                // Cancelled again: nothing more to give back, and a new stream takes it again.
                Step::Post(cancel(2)),
                Step::Post(listen(json!(5), &[uri(PROGRESS)], json!({}))),
                Step::Await(1),
                host.step_engine_holds(PROGRESS, 1),
                host.step_engine_holds(FINISHED, 0),
            ],
        )?;
        // A stream still open at the end of the input: given back with it.
        assert_eq!(host.engine_subscribers(PROGRESS)?, 0, "{served:?}");
        // 2025-11-25: a resource subscribed to twice, unsubscribed twice.
        let (server, host) = EventHost::unread(&settings)?;
        let lines = steps(
            served,
            server,
            vec![
                Step::Send(initialize()),
                Step::Send(on_resource(2, "resources/subscribe", &uri(FINISHED))),
                Step::Send(on_resource(3, "resources/subscribe", &uri(FINISHED))),
                Step::Send(on_resource(4, "resources/subscribe", &uri(PROGRESS))),
                host.step_engine_holds(FINISHED, 1),
                host.step_engine_holds(PROGRESS, 1),
                Step::Send(on_resource(5, "resources/unsubscribe", &uri(FINISHED))),
                host.step_engine_holds(FINISHED, 0),
                Step::Send(on_resource(6, "resources/unsubscribe", &uri(FINISHED))),
                host.step_engine_holds(FINISHED, 0),
                host.step_engine_holds(PROGRESS, 1),
            ],
        )?;
        assert_eq!(answer_of(&lines[8])?["result"], json!({}), "{served:?}");
        assert_eq!(host.engine_subscribers(PROGRESS)?, 0, "{served:?}");
    }
    Ok(())
}

/// Once every place of a topic in the engine is taken (`event.max_subscriptions`), a
/// subscription of a client to it is refused `-32602`, `command.limit_exceeded`, naming the
/// setting and its value, on both revisions and both servers; what the refused subscription
/// took of another topic is given back. Fault posed: the refusal of the engine ignored → the
/// subscription is accepted, and its topic keeps nothing for it.
#[test]
fn the_engine_bound_refuses_a_subscription() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        for latest in [true, false] {
            let (server, host) = EventHost::unread(&settings)?;
            let filled = host.fill(FINISHED)?;
            let asked = if latest {
                listen(json!(2), &[uri(PROGRESS), uri(FINISHED)], json!({}))
            } else {
                on_resource(2, "resources/subscribe", &uri(FINISHED))
            };
            let mut script = Vec::new();
            if !latest {
                script.push(Step::Send(initialize()));
            }
            script.extend([
                Step::Send(asked),
                host.step_engine_holds(PROGRESS, 0),
                host.step_engine_holds(FINISHED, filled),
            ]);
            let lines = steps(served, server, script)?;
            let refused = answer_of(&lines[usize::from(!latest)])?;
            assert_eq!(refused["error"]["code"], -32602, "{served:?}: {refused}");
            let data = &refused["error"]["data"];
            assert_eq!(data["code"], "command.limit_exceeded", "{refused}");
            assert_eq!(data["setting"], "event.max_subscriptions", "{refused}");
            assert_eq!(data["limit"], filled, "{refused}");
            assert_eq!(host.engine_subscribers(FINISHED)?, filled, "{served:?}");
        }
    }
    Ok(())
}

/// A hot reload makes a new registry, without the subscriptions of the one before: the server
/// takes the topics its clients still follow again, in the new one, and they keep their events
/// again; the subscription of the registry gone is not given back to the new one (its number may
/// be another's there). Fault posed: the subscriptions held across a new generation → the topic
/// keeps nothing in the new registry.
#[test]
fn a_followed_subject_is_taken_again_after_a_hot_reload() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::unread(&settings)?;
        let reloading = host.clone();
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                host.step_engine_holds(FINISHED, 1),
                // A new registry, read by no one: the sorter of the new one taken.
                Step::Do(Box::new(move || {
                    reload_registry(&reloading.inner, &[])?;
                    *lock(&reloading.published.sorter) =
                        reloading.inner.held().registry.event_sorter();
                    Ok(())
                })),
                Step::Send(request(2, "ping", json!({}))),
                host.step_engine_holds(FINISHED, 1),
                host.step_publish(FINISHED, 2),
                Step::Send(read_resource(3, &uri(FINISHED), true)),
            ],
        )?;
        let kept = page_of(&answer_of(&lines[7])?["result"])?;
        assert_eq!(
            kept["events"].as_array().map(Vec::len),
            Some(2),
            "{served:?}: {kept}"
        );
        assert_eq!(host.engine_subscribers(FINISHED)?, 0, "{served:?}");
    }
    Ok(())
}

/// An agent's own `event.unsubscribe` of the number of a subscription the server holds in the
/// engine for its resources is answered as of a number unknown to the connection
/// (`command.not_found`), directly or through `command.call`, and the topic keeps its
/// subscription; the agent ends its own subscriptions as before. Fault posed: the number taken
/// as the agent's → the subscription the resources rely on given back from under them.
#[test]
fn an_agent_cannot_end_a_subscription_of_the_server() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::unread(&settings)?;
        // The first subscription of a new registry is numbered 1: the server's, here.
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                host.step_engine_holds(FINISHED, 1),
                Step::Send(call_latest(
                    2,
                    "event.unsubscribe",
                    json!({"subscription": 1}),
                )),
                Step::Send(call_latest(
                    3,
                    "command.call",
                    json!({"name": "event.unsubscribe", "args": {"subscription": 1}}),
                )),
                host.step_engine_holds(FINISHED, 1),
                Step::Send(call_latest(
                    4,
                    "event.subscribe",
                    json!({"topics": [PROGRESS]}),
                )),
                Step::Send(call_latest(
                    5,
                    "event.unsubscribe",
                    json!({"subscription": 2}),
                )),
                host.step_engine_holds(PROGRESS, 0),
            ],
        )?;
        for step in [3, 4] {
            let refused = &answer_of(&lines[step])?["result"]["structuredContent"];
            assert_eq!(
                refused["error"]["code"], "command.not_found",
                "{served:?}: {refused}"
            );
        }
        let own = &answer_of(&lines[7])?["result"]["structuredContent"];
        assert_eq!(own["status"], "done", "{served:?}: {own}");
    }
    Ok(())
}

/// An output that fails once `broken` holds, and says when a write failed: the writer of the
/// server on `rmcp` gone.
#[cfg(feature = "rmcp")]
struct ToldBreaking {
    inner: Breaking,
    failed: Arc<AtomicBool>,
}

#[cfg(feature = "rmcp")]
impl tokio::io::AsyncWrite for ToldBreaking {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        context: &mut std::task::Context<'_>,
        bytes: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        let this = self.get_mut();
        let written = std::pin::Pin::new(&mut this.inner).poll_write(context, bytes);
        if let std::task::Poll::Ready(Err(_)) = &written {
            this.failed.store(true, Ordering::Release);
        }
        written
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.get_mut().inner).poll_flush(context)
    }

    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.get_mut().inner).poll_shutdown(context)
    }
}

/// On `rmcp`, a `resources/unsubscribe` whose answer finds the writer gone ends the service at
/// once: the subscription of the engine it let go is given back all the same, by a thread
/// started before anything the end of the connection stops. Fault posed: the giving back left
/// to a task the end of the service stops before its first turn → held until the connection to
/// the engine ends.
#[cfg(feature = "rmcp")]
#[test]
fn an_unsubscription_as_the_connection_breaks_gives_back() -> Outcome {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let settings = watching_settings()?;
    let (server, host) = EventHost::unread(&settings)?;
    on_rmcp(settings.blocking_threads(), async move {
        let (mut to_server, server_in) = tokio::io::duplex(PIPE);
        let (server_out, from_server) = tokio::io::duplex(PIPE);
        let broken = Arc::new(AtomicBool::new(false));
        let failed = Arc::new(AtomicBool::new(false));
        let output = ToldBreaking {
            inner: Breaking {
                inner: server_out,
                broken: Arc::clone(&broken),
            },
            failed: Arc::clone(&failed),
        };
        let mut serving = tokio::spawn(t3dd_mcp::serve_rmcp(
            server,
            Box::new(server_in),
            Box::new(output),
        ));
        let mut from_server = tokio::io::BufReader::new(from_server).lines();
        for message in [
            initialize(),
            on_resource(2, "resources/subscribe", &uri(FINISHED)),
        ] {
            to_server.write_all(&line_of(&message)).await?;
            tokio::time::timeout(FACT_WAIT, from_server.next_line())
                .await??
                .ok_or("an answer")?;
        }
        let held = host.clone();
        tokio::task::spawn_blocking(move || {
            until("the subscription of the engine", || {
                held.engine_subscribers(FINISHED) == Ok(1)
            })
        })
        .await??;
        // The writer fails on the answer of a `ping`, and is gone.
        broken.store(true, Ordering::Release);
        to_server
            .write_all(&line_of(&request(3, "ping", json!({}))))
            .await?;
        let written_off = Arc::clone(&failed);
        tokio::task::spawn_blocking(move || {
            until("the writer failed", || written_off.load(Ordering::Acquire))
        })
        .await??;
        let unsubscribe = line_of(&on_resource(4, "resources/unsubscribe", &uri(FINISHED)));
        let served = ended_once_broken(&mut serving, &mut to_server, &unsubscribe).await?;
        assert!(served.is_err(), "{served:?}");
        tokio::task::spawn_blocking(move || {
            until("the subscription of the engine given back", || {
                host.engine_subscribers(FINISHED) == Ok(0)
            })
        })
        .await??;
        Ok(())
    })
}

/// A connection that breaks leaves no subscription in the engine: its output fails with a
/// stream open, and the server, ending on that error, gives back what it held. Fault posed: the
/// subscriptions given back at the own end of the input alone → one held for no one.
#[test]
fn no_engine_subscription_outlives_a_broken_connection() -> Outcome {
    let settings = watching_settings()?;
    let (server, host) = EventHost::unread(&settings)?;
    let (lines, written) = std::sync::mpsc::channel::<Vec<u8>>();
    let broken = Arc::new(AtomicBool::new(false));
    let serving = PlanBThread::start(server, BreakingLines::to(lines, &broken));
    serving.send(&listen(json!(1), &[uri(FINISHED)], json!({})))?;
    written.recv_timeout(FACT_WAIT)?;
    until("the subscription of the engine", || {
        host.engine_subscribers(FINISHED) == Ok(1)
    })?;
    broken.store(true, Ordering::Release);
    serving.send(&request(2, "tools/list", json!({})))?;
    let served = serving.end()?;
    assert!(served.is_err(), "{served:?}");
    assert_eq!(host.engine_subscribers(FINISHED)?, 0);
    #[cfg(feature = "rmcp")]
    {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
        let (server, host) = EventHost::unread(&settings)?;
        on_rmcp(settings.blocking_threads(), async move {
            let (mut to_server, server_in) = tokio::io::duplex(PIPE);
            let (server_out, from_server) = tokio::io::duplex(PIPE);
            let broken = Arc::new(AtomicBool::new(false));
            let output = Breaking {
                inner: server_out,
                broken: Arc::clone(&broken),
            };
            let mut serving = tokio::spawn(t3dd_mcp::serve_rmcp(
                server,
                Box::new(server_in),
                Box::new(output),
            ));
            let mut from_server = tokio::io::BufReader::new(from_server).lines();
            to_server
                .write_all(&line_of(&listen(json!(1), &[uri(FINISHED)], json!({}))))
                .await?;
            tokio::time::timeout(FACT_WAIT, from_server.next_line())
                .await??
                .ok_or("the acknowledgment")?;
            let held = host.clone();
            tokio::task::spawn_blocking(move || {
                until("the subscription of the engine", || {
                    held.engine_subscribers(FINISHED) == Ok(1)
                })
            })
            .await??;
            broken.store(true, Ordering::Release);
            let list = line_of(&request(2, "tools/list", json!({})));
            let served = ended_once_broken(&mut serving, &mut to_server, &list).await?;
            assert!(served.is_err(), "{served:?}");
            tokio::task::spawn_blocking(move || {
                until("the subscription of the engine given back", || {
                    host.engine_subscribers(FINISHED) == Ok(0)
                })
            })
            .await??;
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn watches_go_on_after_a_hot_reload() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::over(&[], &settings)?;
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                host.step_publish(FINISHED, 5),
                Step::Await(1),
                Step::Send(read_resource(2, &uri(FINISHED), true)),
                // A hot reload: the events of the new registry are numbered from the start.
                host.step_reload(&[]),
                host.step_publish(FINISHED, 1),
                Step::Await(1),
            ],
        )?;
        assert_eq!(
            lines[7][0]["params"]["uri"],
            uri(FINISHED),
            "{served:?}: {lines:?}"
        );
        assert_eq!(
            updates_of(&lines, &uri(FINISHED)),
            2,
            "{served:?}: {lines:?}"
        );
    }
    Ok(())
}

#[test]
fn a_read_from_before_a_hot_reload_moves_no_watch() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::over(&[], &settings)?;
        // The first read that watches and brings events, from the start of the numbering, is
        // answered under the registry before, the reload done before its answer is taken: its
        // last number, of the numbering before, is past the first of the new one. Both servers
        // take that read before they read the catalogue again.
        let reloading = host.clone();
        host.after_first(Answered::Watch, move || reloading.reload(&[]));
        let old = 5;
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED), uri(PROGRESS)], json!({}))),
                Step::Await(1),
                host.step_publish(PROGRESS, old),
                host.step_after_first(),
                // The events of that read are told, as of the numbering before; then every
                // watch starts again, and the first event of the new numbering is told.
                host.step_publish(FINISHED, 1),
                Step::Await(2),
            ],
        )?;
        assert_eq!(host.after_first_failed(), None, "{served:?}");
        let told: Vec<&Value> = lines[5].iter().map(|line| &line["params"]["uri"]).collect();
        assert_eq!(
            told,
            [&json!(uri(PROGRESS)), &json!(uri(FINISHED))],
            "{served:?}: {lines:?}"
        );
    }
    Ok(())
}

#[test]
fn a_read_held_while_a_request_reads_a_new_catalogue_moves_no_watch() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::over(&[], &settings)?;
        // The first read that watches and brings events, from the start of the numbering, is
        // answered under the registry before; the host reloads it, then holds the answer while
        // a request of the client reads the catalogue of the new generation: the read, prepared
        // under the numbering before, comes back after the server took the new one.
        let (reloaded, on_reload) = std::sync::mpsc::channel::<()>();
        let (go, on_go) = std::sync::mpsc::channel::<()>();
        let reloading = host.clone();
        host.after_first(Answered::Watch, move || {
            reloading.reload(&[])?;
            reloaded.send(()).map_err(|error| error.to_string())?;
            on_go
                .recv_timeout(FACT_WAIT)
                .map_err(|error| error.to_string())
        });
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED), uri(PROGRESS)], json!({}))),
                Step::Await(1),
                host.step_publish(PROGRESS, 5),
                Step::Do(Box::new(move || {
                    on_reload
                        .recv_timeout(FACT_WAIT)
                        .map_err(|error| error.to_string())
                })),
                Step::Send(request(2, "tools/list", json!({"_meta": meta_latest()}))),
                Step::Do(Box::new(move || {
                    go.send(()).map_err(|error| error.to_string())
                })),
                // That read tells nothing and moves no watch: every watch starts again from the
                // start of the new numbering, and its first event is told.
                host.step_publish(FINISHED, 1),
                Step::Await(1),
            ],
        )?;
        assert_eq!(host.after_first_failed(), None, "{served:?}");
        assert_eq!(
            lines[7][0]["params"]["uri"],
            uri(FINISHED),
            "{served:?}: {lines:?}"
        );
        assert!(
            lines[4].iter().all(|line| line.get("method").is_none()),
            "{served:?}: {lines:?}"
        );
    }
    Ok(())
}

#[test]
fn a_vanished_topic_silences_only_itself() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::over(&["weather"], &settings)?;
        let seen = Arc::new(Mutex::new((0, 0)));
        let (counting, kept) = (host.clone(), Arc::clone(&seen));
        let (checking, known) = (host.clone(), Arc::clone(&seen));
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED), uri(CLOUDS)], json!({}))),
                Step::Await(1),
                // The module of one topic goes: the other is still told.
                host.step_reload(&[]),
                host.step_publish(FINISHED, 1),
                Step::Await(1),
                // The topic gone is no longer read, once found apart.
                Step::Do(Box::new(move || {
                    *lock(&kept) = (
                        counting.reads_of(Some(CLOUDS)),
                        counting.apart_reads_of(CLOUDS),
                    );
                    Ok(())
                })),
                Step::Send(read_resource(2, &uri(FINISHED), true)),
                host.step_reads_after(FINISHED, 2),
                Step::Do(Box::new(move || {
                    let now = (
                        checking.reads_of(Some(CLOUDS)),
                        checking.apart_reads_of(CLOUDS),
                    );
                    let then = *lock(&known);
                    if now == then && now.1 == 1 {
                        Ok(())
                    } else {
                        Err(format!("the topic gone read again: {then:?}, then {now:?}"))
                    }
                })),
            ],
        )?;
        assert_eq!(
            lines[1][0]["params"]["notifications"]["resourceSubscriptions"],
            json!([uri(FINISHED), uri(CLOUDS)]),
            "{served:?}"
        );
        assert_eq!(
            lines[4][0]["params"]["uri"],
            uri(FINISHED),
            "{served:?}: {lines:?}"
        );
    }
    Ok(())
}

#[test]
fn a_topic_that_appears_is_watched_once_listened_to_again() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::over(&[], &settings)?;
        let lines = steps(
            served,
            server,
            vec![
                // Not a topic yet: left out of what is accepted.
                Step::Post(listen(json!(1), &[uri(CLOUDS), uri(FINISHED)], json!({}))),
                Step::Await(1),
                host.step_reload(&["weather"]),
                Step::Post(listen(json!(2), &[uri(CLOUDS)], json!({}))),
                Step::Await(1),
                host.step_publish(CLOUDS, 1),
                Step::Await(1),
            ],
        )?;
        let accepted = |rank: usize| lines[rank][0]["params"]["notifications"].clone();
        assert_eq!(
            accepted(1),
            json!({"resourceSubscriptions": [uri(FINISHED)]})
        );
        assert_eq!(accepted(4), json!({"resourceSubscriptions": [uri(CLOUDS)]}));
        let updated = &lines[6][0];
        assert_eq!(
            updated["params"]["uri"],
            uri(CLOUDS),
            "{served:?}: {updated}"
        );
        assert_eq!(stream_of(updated), 2);
    }
    Ok(())
}

#[test]
fn a_connection_closed_with_a_notification_on_its_way_ends() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::over(&[], &settings)?;
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(1), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                // Published, and the input ends before its notification is waited for.
                host.step_publish(FINISHED, 1),
            ],
        )?;
        let end = lines.last().ok_or("the end")?;
        let complete = answer_to(end, &json!(1))?;
        assert_eq!(complete["result"]["resultType"], "complete", "{served:?}");
        // Nothing of the stream after its end.
        let after = end
            .iter()
            .skip_while(|line| line.get("id") != Some(&json!(1)))
            .skip(1)
            .count();
        assert_eq!(after, 0, "{served:?}: {end:?}");
    }
    Ok(())
}

#[test]
fn a_list_change_seen_by_a_watch_is_still_told() -> Outcome {
    let settings = watching_settings()?;
    for served in BOTH {
        let (server, host) = EventHost::over(&[], &settings)?;
        let lines = steps(
            served,
            server,
            vec![
                Step::Send(initialize()),
                Step::Send(on_resource(2, "resources/subscribe", &uri(FINISHED))),
                // A module reloaded, and seen by the read that watches before any request.
                host.step_reload(&["weather"]),
                host.step_reads_after(FINISHED, 2),
                Step::Send(request(3, "tools/list", json!({}))),
            ],
        )?;
        let told: Vec<&str> = lines[4]
            .iter()
            .take_while(|line| line.get("id").is_none())
            .filter_map(|line| line["method"].as_str())
            .collect();
        assert!(
            told.contains(&"notifications/tools/list_changed")
                && told.contains(&"notifications/resources/list_changed"),
            "{served:?}: {:?}",
            lines[4]
        );
    }
    Ok(())
}

#[test]
fn each_revision_has_its_one_way_to_subscribe() -> Outcome {
    let settings = watching_settings()?
        .with_open_subscriptions(least_u32(McpSettings::OPEN_SUBSCRIPTIONS)?)?;
    let latest = |id: u64, method: &str| {
        request(id, method, at_revision(json!({"uri": uri(FINISHED)}), true))
    };
    let listen_of_2025 = request(
        6,
        "subscriptions/listen",
        json!({"notifications": {"resourceSubscriptions": [uri(FINISHED)]}}),
    );
    for served in BOTH {
        let (server, _host) = EventHost::over(&[], &settings)?;
        let lines = steps(
            served,
            server,
            vec![
                // `resources/subscribe` and `resources/unsubscribe` are of `2025-11-25`.
                Step::Send(latest(1, "resources/subscribe")),
                Step::Send(latest(2, "resources/unsubscribe")),
                Step::Post(listen(json!(3), &[uri(FINISHED)], json!({}))),
                Step::Await(1),
                // A subscription of `2025-11-25` beside it is one more: past the bound.
                Step::Send(on_resource(4, "resources/subscribe", &uri(PROGRESS))),
                // `subscriptions/listen` is of `2026-07-28`.
                Step::Send(listen_of_2025.clone()),
            ],
        )?;
        for rank in [0, 1, 5] {
            let refused = answer_of(&lines[rank])?;
            assert_eq!(refused["error"]["code"], -32601, "{served:?}: {refused}");
        }
        let past = answer_of(&lines[4])?;
        assert_eq!(past["error"]["code"], -32602, "{served:?}: {past}");
        assert_eq!(past["error"]["data"]["setting"], "mcp.open_subscriptions");
    }
    Ok(())
}

/// A host of the tests that says when it is dropped (the server that held it is gone), and holds
/// a listing of the topics while the test says so.
#[cfg(feature = "rmcp")]
struct Dropped {
    host: EventHost,
    gone: std::sync::mpsc::Sender<()>,
    hold: Arc<Hold>,
}

/// What [`Dropped`] shares with its test: whether a listing of the topics is held, and came.
#[cfg(feature = "rmcp")]
#[derive(Default)]
struct Hold {
    state: Mutex<Listing>,
    changed: Condvar,
}

/// The listings of the topics of [`Dropped`].
#[cfg(feature = "rmcp")]
#[derive(Default)]
struct Listing {
    /// The next listings are held, until the test lets them go.
    held: bool,
    /// A listing came.
    came: bool,
}

#[cfg(feature = "rmcp")]
impl Hold {
    /// Holds the next listings, or lets them go.
    fn set(&self, held: bool) {
        lock(&self.state).held = held;
        self.changed.notify_all();
    }

    /// Waits until a listing came, at most `FACT_WAIT`.
    fn came(&self) -> Result<(), String> {
        let state = lock(&self.state);
        let (state, _timeout) = self
            .changed
            .wait_timeout_while(state, FACT_WAIT, |state| !state.came)
            .unwrap_or_else(PoisonError::into_inner);
        state
            .came
            .then_some(())
            .ok_or_else(|| "no listing of the topics".to_owned())
    }
}

#[cfg(feature = "rmcp")]
impl McpHost for Dropped {
    fn generation(&self) -> u64 {
        self.host.generation()
    }

    fn catalog(&self) -> Vec<u8> {
        self.host.catalog()
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        if call.name == "event.list_topics" {
            let mut state = lock(&self.hold.state);
            state.came = true;
            self.hold.changed.notify_all();
            // Held while the test says so, at most `FACT_WAIT`.
            let _released = self
                .hold
                .changed
                .wait_timeout_while(state, FACT_WAIT, |state| state.held);
        }
        self.host.call(call)
    }
}

#[cfg(feature = "rmcp")]
impl Drop for Dropped {
    fn drop(&mut self) {
        // The test may have stopped waiting: nothing to tell then.
        let _heard = self.gone.send(());
    }
}

/// A line output that fails once `broken` holds, as a client that went away: what the plan B
/// writes to.
struct BreakingLines {
    inner: ChannelOutput,
    broken: Arc<AtomicBool>,
}

impl BreakingLines {
    /// An output that hands each line to `lines`, until `broken` holds.
    fn to(lines: std::sync::mpsc::Sender<Vec<u8>>, broken: &Arc<AtomicBool>) -> Self {
        Self {
            inner: ChannelOutput {
                lines,
                line: Vec::new(),
            },
            broken: Arc::clone(broken),
        }
    }
}

impl std::io::Write for BreakingLines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.broken.load(Ordering::Acquire) {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        self.inner.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if self.broken.load(Ordering::Acquire) {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        self.inner.flush()
    }
}

#[test]
fn the_plan_b_ends_with_an_output_that_fails() -> Outcome {
    let settings = watching_settings()?;
    let (server, _host) = EventHost::over(&[], &settings)?;
    let (lines, written) = std::sync::mpsc::channel::<Vec<u8>>();
    let broken = Arc::new(AtomicBool::new(false));
    let output = BreakingLines::to(lines, &broken);
    let serving = PlanBThread::start(server, output);
    serving.send(&listen(json!(1), &[uri(FINISHED)], json!({})))?;
    // Its acknowledgment: the stream is open, and watched.
    written.recv_timeout(FACT_WAIT)?;
    // The output fails, a request is not answered, the input ends.
    broken.store(true, Ordering::Release);
    serving.send(&request(2, "tools/list", json!({})))?;
    // The server returns within the bound: no thread of it is left.
    let served = serving.end()?;
    assert!(served.is_err(), "{served:?}");
    Ok(())
}

/// An output that fails once `broken` holds, as a client that went away.
#[cfg(feature = "rmcp")]
struct Breaking {
    inner: tokio::io::DuplexStream,
    broken: Arc<AtomicBool>,
}

#[cfg(feature = "rmcp")]
impl tokio::io::AsyncWrite for Breaking {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        context: &mut std::task::Context<'_>,
        bytes: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        let this = self.get_mut();
        if this.broken.load(Ordering::Acquire) {
            return std::task::Poll::Ready(Err(std::io::ErrorKind::BrokenPipe.into()));
        }
        std::pin::Pin::new(&mut this.inner).poll_write(context, bytes)
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.get_mut().inner).poll_flush(context)
    }

    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.get_mut().inner).poll_shutdown(context)
    }
}

/// Writes `line` to `to_server` until the service `serving`, its output broken, ends: what it
/// returned; fails past [`FACT_WAIT`].
#[cfg(feature = "rmcp")]
async fn ended_once_broken(
    serving: &mut tokio::task::JoinHandle<std::io::Result<()>>,
    to_server: &mut tokio::io::DuplexStream,
    line: &[u8],
) -> Result<std::io::Result<()>, Box<dyn std::error::Error>> {
    use tokio::io::AsyncWriteExt;
    Ok(tokio::time::timeout(FACT_WAIT, async {
        loop {
            if serving.is_finished() || to_server.write_all(line).await.is_err() {
                return (&mut *serving).await;
            }
            tokio::task::yield_now().await;
        }
    })
    .await??)
}

#[cfg(feature = "rmcp")]
#[test]
fn the_watch_ends_with_its_connection() -> Outcome {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    // One place for the calls served at once: a listing held takes it.
    let settings =
        watching_settings()?.with_concurrent_calls(least_u32(McpSettings::CONCURRENT_CALLS)?)?;
    let host = EventHost::new(&[], &settings, Waits::Held)?;
    let (gone, dropped) = std::sync::mpsc::channel();
    let hold = Arc::new(Hold::default());
    let dropping = Dropped {
        host: host.clone(),
        gone,
        hold: Arc::clone(&hold),
    };
    let server = McpServer::new(Box::new(dropping), settings.clone());
    on_rmcp(settings.blocking_threads(), async move {
        let (mut to_server, server_in) = tokio::io::duplex(PIPE);
        let (server_out, from_server) = tokio::io::duplex(PIPE);
        let broken = Arc::new(AtomicBool::new(false));
        let output = Breaking {
            inner: server_out,
            broken: Arc::clone(&broken),
        };
        let mut serving = tokio::spawn(t3dd_mcp::serve_rmcp(
            server,
            Box::new(server_in),
            Box::new(output),
        ));
        let mut from_server = tokio::io::BufReader::new(from_server).lines();
        to_server
            .write_all(&line_of(&listen(json!(1), &[uri(FINISHED)], json!({}))))
            .await?;
        // Its acknowledgment: the stream is open, and watched.
        tokio::time::timeout(FACT_WAIT, from_server.next_line())
            .await??
            .ok_or("the acknowledgment")?;
        // A listing of the topics held in the one place, and a read of a resource waiting for
        // it.
        hold.set(true);
        to_server
            .write_all(&line_of(&request(3, "resources/list", json!({}))))
            .await?;
        let listing = Arc::clone(&hold);
        tokio::task::spawn_blocking(move || listing.came()).await??;
        let levels = host.levels_read();
        to_server
            .write_all(&line_of(&read_resource(4, &uri(FINISHED), false)))
            .await?;
        // The output fails: the service of the connection ends on an error.
        broken.store(true, Ordering::Release);
        let list = line_of(&request(2, "tools/list", json!({})));
        let served = ended_once_broken(&mut serving, &mut to_server, &list).await?;
        assert!(served.is_err(), "{served:?}");
        // The listing let go: the read that waited for its place is gone with its connection,
        // never served.
        hold.set(false);
        // The tasks that watched and served held the server, and its host: all gone.
        tokio::task::spawn_blocking(move || dropped.recv_timeout(FACT_WAIT)).await??;
        assert_eq!(host.levels_read(), levels);
        Ok(())
    })
}

// The settings of the list taken while a session stays open (amendment 33 point 12 (b)).

/// The answers of a list before and after `newer` is posted, of a server over the modules
/// `garden` and `weather` started under `older`; the first page of each, then a page read with
/// the cursor of the first list: what a server of `served` writes.
fn listed_before_and_after(
    served: Served,
    older: &McpSettings,
    newer: McpSettings,
) -> Result<Vec<Vec<Value>>, Box<dyn std::error::Error>> {
    let (server, _host) = mcp_over(&["garden", "weather"], older.clone())?;
    let inbox = server.settings_inbox();
    // At 2025-11-25, where a changed list is told on the connection.
    let list = |id| request(id, "tools/list", json!({}));
    // The cursor of the first list, should it have one, is that of the first page of the first.
    let first = steps(
        served,
        mcp_over(&["garden", "weather"], older.clone())?.0,
        vec![Step::Send(list(1))],
    )?;
    let cursor = answer_of(&first[0])?["result"]["nextCursor"].clone();
    steps(
        served,
        server,
        vec![
            Step::Send(list(1)),
            Step::Do(Box::new(move || {
                inbox.post(&newer);
                Ok(())
            })),
            Step::Send(list(2)),
            Step::Send(request(3, "tools/list", json!({"cursor": cursor}))),
        ],
    )
}

/// The names of the tools of a page of `tools/list` among `lines`.
fn names_listed(lines: &[Value]) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    Ok(tools_of(answer_of(lines)?)?
        .iter()
        .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
        .collect())
}

/// Whether the changed list is told among `lines`, before the answer.
fn told_changed(lines: &[Value]) -> bool {
    lines
        .iter()
        .any(|line| line["method"] == "notifications/tools/list_changed")
}

#[test]
fn mcp_exposure_taken_while_the_session_stays_open() -> Outcome {
    let older = McpSettings::default();
    for served in BOTH {
        let newer = older.clone().with_exposure(Exposure::All);
        let lines = listed_before_and_after(served, &older, newer)?;
        let (before, after) = (names_listed(&lines[0])?, names_listed(&lines[2])?);
        assert!(
            !before.iter().any(|name| name == "weather.cloud.list"),
            "{served:?}"
        );
        assert!(
            after.iter().any(|name| name == "weather.cloud.list"),
            "{served:?}"
        );
        assert!(told_changed(&lines[2]), "{served:?}: {:?}", lines[2]);
    }
    Ok(())
}

#[test]
fn mcp_pinned_taken_while_the_session_stays_open() -> Outcome {
    let older = McpSettings::default();
    for served in BOTH {
        let newer = older
            .clone()
            .with_pinned(&["weather.cloud.list".to_owned()])?;
        let lines = listed_before_and_after(served, &older, newer)?;
        let (before, after) = (names_listed(&lines[0])?, names_listed(&lines[2])?);
        assert!(
            before.iter().any(|name| name == "session.info"),
            "{served:?}"
        );
        assert!(
            !after.iter().any(|name| name == "session.info"),
            "{served:?}"
        );
        assert!(
            after.iter().any(|name| name == "weather.cloud.list"),
            "{served:?}"
        );
        assert!(told_changed(&lines[2]), "{served:?}");
    }
    Ok(())
}

#[test]
fn mcp_domains_taken_while_the_session_stays_open() -> Outcome {
    let older = McpSettings::default()
        .with_exposure(Exposure::Domains)
        .with_domains(&["garden".to_owned()])?;
    for served in BOTH {
        let newer = older.clone().with_domains(&["weather".to_owned()])?;
        let lines = listed_before_and_after(served, &older, newer)?;
        let (before, after) = (names_listed(&lines[0])?, names_listed(&lines[2])?);
        assert!(
            before.iter().any(|name| name == "garden.plant.list"),
            "{served:?}"
        );
        assert!(
            !after.iter().any(|name| name.starts_with("garden.")),
            "{served:?}"
        );
        assert!(
            after.iter().any(|name| name == "weather.cloud.list"),
            "{served:?}"
        );
        assert!(told_changed(&lines[2]), "{served:?}");
    }
    Ok(())
}

#[test]
fn mcp_list_page_size_taken_while_the_session_stays_open() -> Outcome {
    let least = least_u32(McpSettings::LIST_PAGE_SIZE)?;
    let older = all_by(least)?;
    for served in BOTH {
        let newer = older.clone().with_list_page_size(least + 1)?;
        let lines = listed_before_and_after(served, &older, newer)?;
        let (before, after) = (names_listed(&lines[0])?, names_listed(&lines[2])?);
        assert_eq!(before.len(), usize::try_from(least)?, "{served:?}");
        assert_eq!(after.len(), usize::try_from(least + 1)?, "{served:?}");
        assert!(told_changed(&lines[2]), "{served:?}");
        // A cursor of the list before is refused, never answered by a page of the new one.
        let refused = answer_of(&lines[3])?;
        assert_eq!(refused["error"]["code"], -32602, "{served:?}: {refused}");
    }
    Ok(())
}

#[test]
fn a_new_list_is_told_on_the_stream_that_asked_it() -> Outcome {
    let least = least_u32(McpSettings::LIST_PAGE_SIZE)?;
    let older = all_by(least)?;
    for served in BOTH {
        // The cursor of the first page of the first list.
        let first = steps(
            served,
            mcp_over(&["garden", "weather"], older.clone())?.0,
            vec![Step::Send(list_page(1, None))],
        )?;
        let cursor = answer_of(&first[0])?["result"]["nextCursor"]
            .as_str()
            .map(str::to_owned);
        let (server, _host) = mcp_over(&["garden", "weather"], older.clone())?;
        let inbox = server.settings_inbox();
        let newer = older.clone().with_list_page_size(least + 1)?;
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(listen(json!(9), &[], json!({"toolsListChanged": true}))),
                Step::Await(1),
                Step::Send(list_page(1, None)),
                Step::Do(Box::new(move || {
                    inbox.post(&newer);
                    Ok(())
                })),
                Step::Send(list_page(2, None)),
                // A cursor of the list before is refused at `2026-07-28` too.
                Step::Send(list_page(3, cursor.as_deref())),
            ],
        )?;
        let refused = answer_of(&lines[5])?;
        assert_eq!(refused["error"]["code"], -32602, "{served:?}: {refused}");
        // Told while the connection is served, never only at its end.
        let told = notices(
            &lines[..lines.len() - 1],
            "notifications/tools/list_changed",
        );
        assert_eq!(told.len(), 1, "{served:?}: {lines:?}");
        assert_eq!(stream_of(told[0]), 9, "{served:?}: never out of a stream");
        assert_eq!(
            notices(&lines, "notifications/tools/list_changed").len(),
            1,
            "{served:?}"
        );
    }
    Ok(())
}

#[test]
fn the_manual_table_matches_the_declarations() -> Outcome {
    use t3dd_settings::{FieldIndex, SettingSetValue, SettingValue};
    let manual = include_str!("../../../docs/manual/mcp.md");
    let defaults = McpSettings::default();
    let set = defaults.decl();
    // The settings of the table: those of the events and of their subscriptions.
    let of_the_table = |name: &str| name.starts_with("mcp.event_") || name.contains("subscription");
    let mut expected = Vec::new();
    for (rank, decl) in set.settings.iter().enumerate() {
        if of_the_table(decl.name) {
            let field = FieldIndex(u16::try_from(rank)?);
            let SettingValue::Unsigned(default) = defaults.read(field) else {
                return Err(format!("{}: a default without a sign", decl.name).into());
            };
            expected.push((decl.name, SettingRef { set, field }, default));
        }
    }
    // Every row of the table is a setting expected, once.
    let rows: Vec<&str> = manual
        .lines()
        .filter(|line| line.starts_with("| `mcp."))
        .collect();
    for row in &rows {
        let named = row.split('`').nth(1).unwrap_or_default();
        assert!(
            expected.iter().any(|(name, _, _)| *name == named),
            "a row of no setting of the table: {row}"
        );
    }
    assert_eq!(rows.len(), expected.len(), "{rows:?}");
    // Every setting expected has its row, its default and its bounds.
    for (name, setting, default) in expected {
        let head = format!("| `{name}` |");
        let row = rows
            .iter()
            .find(|line| line.starts_with(&head))
            .ok_or_else(|| format!("{name}: a row of the table of the manual"))?;
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        let (least, most) = unsigned_bounds(setting)?;
        assert_eq!(
            cells.get(2).copied(),
            Some(default.to_string().as_str()),
            "{row}"
        );
        assert_eq!(
            cells.get(3).copied(),
            Some(format!("{least} to {most}").as_str()),
            "{row}"
        );
    }
    Ok(())
}

// A host that serves MCP itself holds a wait until its answer of end (`GateHost`).

/// A gate over a registry of the foundation and of `garden`, as a host that serves MCP itself
/// holds it, and how many calls are in it now.
#[derive(Clone)]
struct CountedGate {
    gate: GateHost,
    inside: Arc<AtomicUsize>,
}

impl CountedGate {
    /// A server under `settings` over a gate whose source has the scopes of `settings`; and the
    /// gate.
    fn over(settings: &McpSettings) -> Result<(McpServer, Self), Box<dyn std::error::Error>> {
        let source = CallSource::new(
            7,
            CallOrigin::Link,
            settings.grants(),
            (AuthorKind::Agent, 3),
            false,
        );
        let gate = GateHost::new(
            Arc::new(registry(&["garden"], None)?),
            source,
            settings,
            &StdThreads,
        )?;
        let host = Self {
            gate,
            inside: Arc::default(),
        };
        Ok((
            McpServer::new(Box::new(host.clone()), settings.clone()),
            host,
        ))
    }

    /// Waits until a wait is held: the call in the gate, and the router, woken by it once it
    /// brought the nearest deadline from none to its own, asleep again after `asleep` sleeps.
    fn held(&self, asleep: u64) -> Result<(), String> {
        until("a wait held by the gate", || {
            self.gate.router_sleeps() > asleep && self.inside.load(Ordering::Acquire) == 1
        })
    }

    /// A step that waits until a wait is held ([`CountedGate::held`]).
    fn step_held(&self, asleep: u64) -> Step {
        let host = self.clone();
        Step::Do(Box::new(move || host.held(asleep)))
    }

    /// The answer of the gate, counted inside it while it answers.
    fn counted<R>(&self, answer: impl FnOnce(&GateHost) -> R) -> R {
        self.inside.fetch_add(1, Ordering::AcqRel);
        let answer = answer(&self.gate);
        self.inside.fetch_sub(1, Ordering::AcqRel);
        answer
    }

    /// Waits until no call is in the gate.
    fn left(&self) -> Result<(), String> {
        until("no call in the gate", || {
            self.inside.load(Ordering::Acquire) == 0
        })
    }
}

impl McpHost for CountedGate {
    fn generation(&self) -> u64 {
        self.gate.generation()
    }

    fn catalog(&self) -> Vec<u8> {
        self.gate.catalog()
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        self.counted(|gate| gate.call(call))
    }

    /// Relayed, as `call`: the server reads the answers of the gate by their values.
    fn call_value(&self, call: &HostCall<'_>) -> Value {
        self.counted(|gate| gate.call_value(call))
    }

    fn call_cancelled(&self, cancelled: &AtomicBool) {
        self.gate.call_cancelled(cancelled);
    }
}

/// A read of `job.finished` that waits for an event no test publishes: held by the gate.
fn held_read(id: u64) -> Value {
    call_latest(
        id,
        "event.read",
        json!({"topics": ["job.finished"], "wait_ms": LONG_WAIT_MS}),
    )
}

#[test]
fn a_cancelled_held_wait_gives_its_place_back_to_the_server() -> Outcome {
    // One call served at once: the next call is served only from the place of the cancelled
    // one.
    let settings =
        McpSettings::default().with_concurrent_calls(least_u32(McpSettings::CONCURRENT_CALLS)?)?;
    for served in BOTH {
        let (server, host) = CountedGate::over(&settings)?;
        let asleep = asleep_at_rest(&host.gate)?;
        let lines = steps(
            served,
            server,
            vec![
                Step::Post(held_read(1)),
                host.step_held(asleep),
                // Its client cancels it: the gate lets it go, its thread and its place come back,
                // and the next call is served.
                Step::Post(cancel(1)),
                Step::Send(call_latest(2, "garden.plant.list", json!({}))),
            ],
        )?;
        host.left()?;
        host.gate.close();
        let answer = answer_to(&lines[3], &json!(2))?;
        assert_eq!(answer["result"]["isError"], false, "{served:?}: {answer}");
        for line in lines.iter().flatten() {
            assert_ne!(
                line["id"], 1,
                "{served:?}: an answer to a cancelled call: {line}"
            );
        }
    }
    Ok(())
}

/// The output of `served` fails while the gate holds a wait: the server returns on the error,
/// never waiting for the end of the wait, and no call is left in the gate.
fn lost_with_a_held_wait(served: Served) -> Outcome {
    let settings = McpSettings::default();
    let (server, host) = CountedGate::over(&settings)?;
    let asleep = asleep_at_rest(&host.gate)?;
    let broken = Arc::new(AtomicBool::new(false));
    match served {
        Served::PlanB => {
            let (lines, _written) = std::sync::mpsc::channel::<Vec<u8>>();
            let output = BreakingLines::to(lines, &broken);
            let serving = PlanBThread::start(server, output);
            serving.send(&held_read(1))?;
            host.held(asleep)?;
            // The output fails: the answer of the next request is not written.
            broken.store(true, Ordering::Release);
            serving.send(&request(2, "ping", json!({})))?;
            let returned = serving.end()?;
            assert!(returned.is_err(), "{returned:?}");
        }
        #[cfg(feature = "rmcp")]
        Served::Rmcp => {
            use tokio::io::AsyncWriteExt;
            let held = host.clone();
            on_rmcp(settings.blocking_threads(), async move {
                let (mut to_server, server_in) = tokio::io::duplex(PIPE);
                let (server_out, _from_server) = tokio::io::duplex(PIPE);
                let output = Breaking {
                    inner: server_out,
                    broken: Arc::clone(&broken),
                };
                let mut serving = tokio::spawn(t3dd_mcp::serve_rmcp(
                    server,
                    Box::new(server_in),
                    Box::new(output),
                ));
                to_server.write_all(&line_of(&held_read(1))).await?;
                let waited = held.clone();
                tokio::task::spawn_blocking(move || waited.held(asleep)).await??;
                // The output fails: the service of the connection ends on an error, once a list
                // it answers itself is not written.
                broken.store(true, Ordering::Release);
                let list = line_of(&request(2, "tools/list", json!({})));
                let returned = ended_once_broken(&mut serving, &mut to_server, &list).await?;
                assert!(returned.is_err(), "{returned:?}");
                // The call the gate held let go: no thread of blocking outlives the connection.
                tokio::task::spawn_blocking(move || held.left()).await??;
                Ok(())
            })?;
        }
    }
    host.left()?;
    host.gate.close();
    Ok(())
}

#[test]
fn a_lost_connection_lets_its_held_waits_go() -> Outcome {
    for served in BOTH {
        lost_with_a_held_wait(served).map_err(|error| format!("{served:?}: {error}"))?;
    }
    Ok(())
}

// What becomes of the lines queued for the output when a connection ends on an error.

/// An input that gives `bytes`, then fails: a client whose connection breaks after it wrote.
struct FailingAfter {
    bytes: std::io::Cursor<Vec<u8>>,
}

impl FailingAfter {
    /// The input of `messages`, one line each, then a failure.
    fn new(messages: &[Value]) -> Self {
        Self {
            bytes: std::io::Cursor::new(input_of(messages)),
        }
    }

    /// The bytes left, copied into `out`; the failure once none are left.
    fn give(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        match std::io::Read::read(&mut self.bytes, out)? {
            0 if !out.is_empty() => Err(std::io::ErrorKind::ConnectionReset.into()),
            given => Ok(given),
        }
    }
}

impl std::io::Read for FailingAfter {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        self.give(out)
    }
}

#[cfg(feature = "rmcp")]
impl tokio::io::AsyncRead for FailingAfter {
    fn poll_read(
        self: std::pin::Pin<&mut Self>,
        _context: &mut std::task::Context<'_>,
        out: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        let given = self.get_mut().give(out.initialize_unfilled());
        std::task::Poll::Ready(given.map(|given| out.advance(given)))
    }
}

/// The bytes the pipe of the output holds before its writer waits, fewer than a line: the
/// writer of the server on `rmcp` is held in the middle of its first line until the test reads,
/// after the server returned.
#[cfg(feature = "rmcp")]
const NARROW_PIPE: usize = 16;

/// Two lists asked, then the input fails: what `served` returns, and every line it wrote, read
/// once it returned.
fn queued_then_unreadable(
    served: Served,
) -> Result<(std::io::Result<()>, Vec<Value>), Box<dyn std::error::Error>> {
    let (server, _host) = mcp_over(&["garden"], McpSettings::default())?;
    let lists = [
        request(1, "tools/list", json!({})),
        request(2, "tools/list", json!({})),
    ];
    match served {
        Served::PlanB => {
            let mut server = server;
            let mut written = Vec::new();
            let input = std::io::BufReader::new(FailingAfter::new(&lists));
            let returned = serve_lines(&mut server, Box::new(input), &mut written);
            Ok((returned, lines_of(&written)?))
        }
        #[cfg(feature = "rmcp")]
        Served::Rmcp => on_rmcp(server.settings().blocking_threads(), async move {
            use tokio::io::AsyncBufReadExt;
            let (server_out, from_server) = tokio::io::duplex(NARROW_PIPE);
            // Both answers queued, the first held in the middle of its line: the server
            // returns on the failure of its input before the test reads anything.
            let returned = tokio::time::timeout(
                FACT_WAIT,
                t3dd_mcp::serve_rmcp(
                    server,
                    Box::new(FailingAfter::new(&lists)),
                    Box::new(server_out),
                ),
            )
            .await?;
            let mut lines = tokio::io::BufReader::new(from_server).lines();
            let mut got = Vec::new();
            while let Some(line) = tokio::time::timeout(FACT_WAIT, lines.next_line()).await?? {
                got.push(serde_json::from_str(&line)?);
            }
            Ok((returned, got))
        }),
    }
}

#[test]
fn the_lines_queued_when_the_input_fails_are_written_whole() -> Outcome {
    for served in BOTH {
        let (returned, written) = queued_then_unreadable(served)?;
        assert!(returned.is_err(), "{served:?}: {returned:?}");
        // Every answer made before the failure, each whole; nothing after. On `rmcp`, they wait
        // in the queue of the writer, held in the middle of the first line, when the input
        // fails. The plan B has no queue (each answer is written in the turn it is made): its
        // half only says that both are written, and the server returns the error.
        let ids: Vec<&Value> = written.iter().map(|line| &line["id"]).collect();
        assert_eq!(ids, [&json!(1), &json!(2)], "{served:?}: {written:?}");
        for line in &written {
            assert!(line["result"]["tools"].is_array(), "{served:?}: {line}");
        }
    }
    Ok(())
}

/// A list answered, then the output fails, and more lists come: what `served` returns once it
/// stopped, and the lines the client read.
fn answered_then_broken(
    served: Served,
) -> Result<(std::io::Result<()>, Vec<Value>), Box<dyn std::error::Error>> {
    let (server, _host) = mcp_over(&["garden"], McpSettings::default())?;
    let broken = Arc::new(AtomicBool::new(false));
    match served {
        Served::PlanB => {
            let (lines, written) = std::sync::mpsc::channel::<Vec<u8>>();
            let output = BreakingLines::to(lines, &broken);
            let serving = PlanBThread::start(server, output);
            serving.send(&request(1, "tools/list", json!({})))?;
            let first = written.recv_timeout(FACT_WAIT)?;
            broken.store(true, Ordering::Release);
            serving.send(&request(2, "tools/list", json!({})))?;
            serving.send(&request(3, "tools/list", json!({})))?;
            // The reader of the plan B ends with its input.
            let returned = serving.end()?.map_err(std::io::Error::other);
            let mut got = vec![serde_json::from_slice(&first)?];
            for line in written.try_iter() {
                got.push(serde_json::from_slice(&line)?);
            }
            Ok((returned, got))
        }
        #[cfg(feature = "rmcp")]
        Served::Rmcp => on_rmcp(server.settings().blocking_threads(), async move {
            use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
            let (mut to_server, server_in) = tokio::io::duplex(PIPE);
            let (server_out, from_server) = tokio::io::duplex(PIPE);
            let output = Breaking {
                inner: server_out,
                broken: Arc::clone(&broken),
            };
            let mut serving = tokio::spawn(t3dd_mcp::serve_rmcp(
                server,
                Box::new(server_in),
                Box::new(output),
            ));
            let mut from_server = tokio::io::BufReader::new(from_server).lines();
            to_server
                .write_all(&line_of(&request(1, "tools/list", json!({}))))
                .await?;
            let first = tokio::time::timeout(FACT_WAIT, from_server.next_line())
                .await??
                .ok_or("the first answer")?;
            broken.store(true, Ordering::Release);
            // The service ends on the failure of its output, its input still open.
            let list = line_of(&request(2, "tools/list", json!({})));
            let returned = ended_once_broken(&mut serving, &mut to_server, &list).await?;
            drop(to_server);
            let mut got = vec![serde_json::from_str(&first)?];
            while let Some(line) =
                tokio::time::timeout(FACT_WAIT, from_server.next_line()).await??
            {
                got.push(serde_json::from_str(&line)?);
            }
            Ok((returned, got))
        }),
    }
}

#[test]
fn the_lines_queued_when_the_output_fails_are_dropped() -> Outcome {
    for served in BOTH {
        let (returned, read) = answered_then_broken(served)?;
        // The server stops on the failure, and nothing reaches the client after it.
        assert!(returned.is_err(), "{served:?}: {returned:?}");
        let ids: Vec<&Value> = read.iter().map(|line| &line["id"]).collect();
        assert_eq!(ids, [&json!(1)], "{served:?}: {read:?}");
    }
    Ok(())
}

// A call its client cancelled, then a connection that breaks before the host answers it.

/// What the host saw in [`cancelled_then_broken`].
struct CancelledThenBroken {
    /// The arguments of each `job.cancel`.
    cancels: Vec<String>,
    /// The times the server told a call cancelled.
    told_cancelled: u32,
}

/// On `served`, a call held in the host until let go, then launching a job (`bake.hold`),
/// cancelled by its client, then the output broken before the host answers, while a second
/// call no one cancelled is held too (a `job.wait`, which launches no job): what the host saw,
/// read once the service ended, so that a late second cancellation would be seen. The loss of
/// the connection tells the host of the second call; the test waits for that before it lets
/// the calls go, so that the first ends past the loss.
fn cancelled_then_broken(
    served: Served,
) -> Result<CancelledThenBroken, Box<dyn std::error::Error>> {
    let host = Jobs::default();
    let server = McpServer::new(Box::new(host.clone()), McpSettings::default());
    let broken = Arc::new(AtomicBool::new(false));
    let launch = call_latest(1, "bake.hold", json!({}));
    let witness = call_latest(
        2,
        "job.wait",
        json!({"id": "1v1", "wait_ms": HELD_WAIT.as_millis()}),
    );
    match served {
        Served::PlanB => {
            let (lines, _written) = std::sync::mpsc::channel::<Vec<u8>>();
            let serving = PlanBThread::start(server, BreakingLines::to(lines, &broken));
            serving.send(&launch)?;
            serving.send(&witness)?;
            drop(host.until(|seen| seen.holding == 2)?);
            serving.send(&cancel(1))?;
            drop(host.until(|seen| seen.told_cancelled == 1)?);
            // The output fails on the answer of a request: the loop ends on its error, and the
            // calls in flight are cancelled, the host told of the one not cancelled yet.
            broken.store(true, Ordering::Release);
            serving.send(&request(3, "ping", json!({})))?;
            host.release(&mut *host.until(|seen| seen.told_cancelled >= 2)?);
            let returned = serving.end()?;
            assert!(returned.is_err(), "{returned:?}");
        }
        #[cfg(feature = "rmcp")]
        Served::Rmcp => {
            let held = &host;
            on_rmcp(McpSettings::default().blocking_threads(), async move {
                use tokio::io::AsyncWriteExt;
                let (mut to_server, server_in) = tokio::io::duplex(PIPE);
                let (server_out, _from_server) = tokio::io::duplex(PIPE);
                let output = Breaking {
                    inner: server_out,
                    broken: Arc::clone(&broken),
                };
                let mut serving = tokio::spawn(t3dd_mcp::serve_rmcp(
                    server,
                    Box::new(server_in),
                    Box::new(output),
                ));
                let waited = |done: fn(&JobsSeen) -> bool| {
                    let held = held.clone();
                    tokio::task::spawn_blocking(move || held.until(done).map(drop))
                };
                to_server.write_all(&line_of(&launch)).await?;
                to_server.write_all(&line_of(&witness)).await?;
                waited(|seen| seen.holding == 2).await??;
                to_server.write_all(&line_of(&cancel(1))).await?;
                waited(|seen| seen.told_cancelled == 1).await??;
                broken.store(true, Ordering::Release);
                let list = line_of(&request(3, "tools/list", json!({})));
                let returned = ended_once_broken(&mut serving, &mut to_server, &list).await?;
                assert!(returned.is_err(), "{returned:?}");
                drop(to_server);
                waited(|seen| seen.told_cancelled >= 2).await??;
                held.release(&mut held.seen());
                // The requests of the calls outlive their connection: the service ends with
                // them, when no server holds the host any more.
                tokio::time::timeout(FACT_WAIT, async {
                    while !held.alone() {
                        tokio::task::yield_now().await;
                    }
                })
                .await?;
                Ok(())
            })?;
        }
    }
    assert!(host.alone(), "{served:?}: the service ended");
    let seen = host.seen();
    Ok(CancelledThenBroken {
        cancels: seen.cancels.clone(),
        told_cancelled: seen.told_cancelled,
    })
}

#[test]
fn a_call_cancelled_then_its_connection_broken_has_its_job_cancelled_once() -> Outcome {
    for served in BOTH {
        let seen = cancelled_then_broken(served)?;
        // The job of the call the client cancelled is cancelled once; the call no one cancelled
        // launched none. The host was told once of each call: by the client, then by the loss.
        assert_eq!(seen.cancels, [r#"{"id":"1v1"}"#], "{served:?}");
        assert_eq!(seen.told_cancelled, 2, "{served:?}");
    }
    Ok(())
}
