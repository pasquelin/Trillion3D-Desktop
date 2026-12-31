//! An agent of MCP works in an editor that runs, without a window of the system: it speaks the protocol
//! line by line to the server the tool runs (`t3dd_mcp`), which reaches the editor by its entry
//! point, as `t3dd mcp` does. The loop is the one of the editor, the graphics card the reference one.

use std::io::{BufRead, BufReader, PipeReader, PipeWriter, Write};
use std::path::Path;
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::Instant;

use base64::Engine as _;
use serde_json::{Value, json};
use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_command::{CALL_BY_NAME, CallOrigin, Grants};
use t3dd_controls::canvas::rgb;
use t3dd_link::{ClientCall, LinkClient};
use t3dd_mcp::{HostCall, McpHost, McpServer, McpSettings};

use super::engine_change::tests::{Told, in_a_loop, serves};
use super::engine_window::EngineWindow;
use crate::display::tests::PaintedWindow;
use crate::engine_host::HostWake;
use crate::link::tests::{announced_whole, answered_by, answered_on, client_of_mcp};
use crate::test_kit::{host_turn, until};

/// Fixed (test): the colour the window paints its image with.
const PAINTED: [u8; 3] = [200, 40, 90];

/// Fixed (test): how long an agent waits for a job in one call: without a wait, a job just over may be
/// told before its result.
const WAIT_MS: u32 = 500;

/// The editor the server reaches: its entry point, as the tool attaches to it.
struct OverTheLink {
    link: Mutex<LinkClient>,
    catalog: Vec<u8>,
}

impl McpHost for OverTheLink {
    fn generation(&self) -> u64 {
        1
    }

    fn catalog(&self) -> Vec<u8> {
        self.catalog.clone()
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        let mut link = self.link.lock().unwrap_or_else(|held| held.into_inner());
        match link.call(&ClientCall::new(call.name, call.args)) {
            Ok(envelope) => envelope.bytes().to_vec(),
            Err(error) => panic!("{}: {error}", call.name),
        }
    }
}

/// An agent of MCP: what it writes, what it reads, and the server on the thread it runs on.
struct Agent {
    says: PipeWriter,
    hears: BufReader<PipeReader>,
    server: JoinHandle<std::io::Result<()>>,
    asked: u64,
}

impl Agent {
    /// Opens a session with a server that reaches the editor announced `at`, under the settings by
    /// default.
    fn open(at: &Path) -> std::io::Result<Self> {
        let settings = McpSettings::default();
        let mut link = client_of_mcp("test-agent", settings.grants(), at);
        let read = answered_on(&mut link, "command.get_catalog", r#"{"format":"full"}"#);
        let catalog = read["result"]["catalog"].as_str().unwrap_or_default();
        let host = OverTheLink {
            link: Mutex::new(link),
            catalog: catalog.as_bytes().to_vec(),
        };
        let mut server = McpServer::new(Box::new(host), settings);
        let (heard, says) = std::io::pipe()?;
        let (hears, mut answers) = std::io::pipe()?;
        let server = std::thread::spawn(move || {
            t3dd_mcp::serve_lines(&mut server, Box::new(BufReader::new(heard)), &mut answers)
        });
        let mut agent = Self {
            says,
            hears: BufReader::new(hears),
            server,
            asked: 0,
        };
        let opened = agent.ask(
            "initialize",
            &json!({
                "protocolVersion": t3dd_mcp::PROTOCOL_WITH_INITIALIZE, "capabilities": {},
                "clientInfo": {"name": "test-agent", "version": "1"},
            }),
        )?;
        assert!(opened["result"]["serverInfo"].is_object(), "{opened}");
        agent.say(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(agent)
    }

    fn say(&mut self, message: &Value) -> std::io::Result<()> {
        writeln!(self.says, "{message}")
    }

    /// The answer of the server to `method`.
    fn ask(&mut self, method: &str, params: &Value) -> std::io::Result<Value> {
        self.asked += 1;
        let id = self.asked;
        self.say(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        loop {
            let mut line = String::new();
            assert_ne!(self.hears.read_line(&mut line)?, 0, "{method}: no answer");
            let message: Value = serde_json::from_str(&line)?;
            if message["id"] == id {
                return Ok(message);
            }
        }
    }

    /// What the tool that calls by its name gives for the command `name`.
    fn call(&mut self, name: &str, args: &Value) -> std::io::Result<Value> {
        let arguments = json!({"name": name, "args": args});
        let params = json!({"name": CALL_BY_NAME, "arguments": arguments});
        let answer = self.ask("tools/call", &params)?;
        assert!(answer["result"].is_object(), "{name}: {answer}");
        Ok(answer["result"].clone())
    }

    /// Calls `name`, which waits for a person, who agrees by `person` — for the session when `session`
    /// — and has it done.
    fn agreed(
        &mut self,
        (name, args): (&str, &Value),
        session: bool,
        person: &mut dyn FnMut(&str, &str) -> Value,
    ) -> std::io::Result<()> {
        let asked = self.call(name, args)?;
        let error = &asked["structuredContent"]["error"];
        let needs = t3dd_command::codes::NEEDS_CONFIRMATION.as_str();
        assert_eq!(error["code"], needs, "{asked}");
        let answer = json!({"token": error["details"]["token"], "session": session});
        let given = person("confirmation.approve", &answer.to_string());
        assert_eq!(given["status"], "done", "{given}");
        Ok(())
    }

    /// What the tool shows of the job of the command `name`, once over.
    fn ended(&mut self, name: &str, args: &Value) -> std::io::Result<Value> {
        let started = self.call(name, args)?;
        let job = &started["structuredContent"]["job"];
        assert!(job.is_string(), "{name}: {started}");
        // A wait ends at its own bound, the job still running or its result still on its way: asked
        // again.
        let limit = Instant::now() + TEST_WAIT_LIMIT;
        loop {
            let seen = self.call("job.wait", &json!({"id": job, "wait_ms": WAIT_MS}))?;
            let told = seen["structuredContent"]["result"]["result"].as_str();
            let over = told.is_some_and(|told| !told.is_empty());
            if over || Instant::now() >= limit {
                return Ok(seen);
            }
        }
    }

    /// The result of the command `name`, done.
    fn done(&mut self, name: &str, args: &Value) -> std::io::Result<Value> {
        let answer = self.call(name, args)?;
        let envelope = &answer["structuredContent"];
        assert_eq!(envelope["status"], "done", "{name}: {answer}");
        Ok(envelope["result"].clone())
    }

    fn close(self) -> std::io::Result<()> {
        drop(self.says);
        match self.server.join() {
            Ok(ended) => ended,
            Err(failed) => std::panic::resume_unwind(failed),
        }
    }
}

/// The pixel in the middle of the image `block` of MCP, and its size.
fn seen_in(block: &Value) -> Result<([u8; 3], [u32; 2]), Box<dyn std::error::Error>> {
    assert_eq!(block["mimeType"], "image/png", "{block}");
    let data = block["data"].as_str().unwrap_or_default();
    let file = base64::engine::general_purpose::STANDARD.decode(data)?;
    let mut reader = png::Decoder::new(std::io::Cursor::new(file)).read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().unwrap_or_default()];
    let read = reader.next_frame(&mut pixels)?;
    let middle = (read.height / 2) as usize * read.line_size
        + (read.width / 2) as usize * read.color_type.samples();
    let pixel = [0, 1, 2].map(|part: usize| pixels[middle + part]);
    Ok((pixel, [read.width, read.height]))
}

/// An agent finds a command by a plain word, makes an object with a shape, a place and a name, reads it,
/// changes its colour, is refused what loses work until a person agrees, and sees the window. Faults
/// to be seen: a request to confirm nobody can answer; an image that is no block of MCP; an object
/// made whose handle is not given.
#[test]
fn an_agent_of_mcp_works_and_sees_its_work() {
    let mut turn = host_turn();
    let folder = turn.alone();
    let runtime = folder.runtime();
    let mut facts = folder.facts_with_runtime();
    facts.push("--set=gpu.backend=reference".to_owned());
    in_a_loop(|tell, said| {
        let _told = tell.send(Told::Open(folder.project(), facts));
        let Some(registry) = serves(said).upgrade() else {
            panic!("the engine serves");
        };
        assert!(until(|| announced_whole(&runtime).is_some()));
        let at = announced_whole(&runtime).unwrap_or_default();
        let worked = works(&mut |name, args| answered_by(&at, name, args), &at);
        worked.unwrap_or_else(|error| panic!("the agent works: {error}"));

        // The window of the editor: held by the module `window`, painted by the test.
        let source = registry.open_local_source(
            CallOrigin::Local,
            Grants::interface().grant_all(),
            (t3dd_command::AuthorKind::Person, 0),
            Box::new(crate::engine_host::WindowWaker(HostWake::new())),
        );
        let source = source.unwrap_or_else(|error| panic!("a source: {error}"));
        let mut window = EngineWindow::new((registry, source), false);
        let mut refused = Vec::new();
        assert!(
            until(|| {
                refused.extend(window.follow());
                window.id().is_some()
            }),
            "{refused:?}"
        );
        let seen = sees(&at);
        drop(window);
        let ([red, green, blue], size) = seen.unwrap_or_else(|error| panic!("sees: {error}"));
        assert_eq!([red, green, blue], PAINTED, "of {size:?} pixels");
    });
}

/// The work of the agent on the editor announced `at`; `person` calls a command as a person does.
fn works(
    person: &mut dyn FnMut(&str, &str) -> Value,
    at: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::open(at)?;
    let tools = agent.ask("tools/list", &json!({}))?;
    let listed = tools["result"]["tools"].as_array();
    assert!(
        listed.is_some_and(|tools| tools.iter().any(|tool| tool["name"] == CALL_BY_NAME)),
        "{tools}"
    );
    for (word, command) in [
        ("cube", "editor.entity.create"),
        ("color", "editor.colour.set"),
        ("light", "editor.entity.create"),
        ("screenshot", "editor.capture"),
    ] {
        let found = agent.done("command.search", &json!({"query": word}))?;
        assert!(found.to_string().contains(command), "{word}: {found}");
    }
    let made =
        json!({"kind": "cube", "position": {"x": 3.0, "y": 1.0, "z": -2.0}, "name": "Tower"});
    // Its first change waits for a person, who agrees for the session: the next ones ask nobody.
    agent.agreed(("editor.entity.create", &made), true, person)?;
    let first = agent.done("editor.entity.get", &json!({"name": "Tower"}))?;
    assert_eq!(first["position"], made["position"], "{first}");
    let made = json!({"kind": "cube", "position": {"x": 6.0, "y": 1.0, "z": 0.0}, "name": "Gate"});
    let made = agent.done("editor.entity.create", &made)?;
    let entity = &made["entity"];
    assert!(entity.is_object(), "{made}");
    let red = json!({"entity": entity, "red": 250, "green": 10, "blue": 20});
    agent.done("editor.colour.set", &red)?;
    let read = agent.done("editor.entity.get", &json!({"name": "Gate"}))?;
    assert_eq!(&read["entity"], entity, "{read}");
    assert_eq!(
        (&read["red"], &read["position"]["x"]),
        (&json!(250), &json!(6.0))
    );

    agent.done("editor.entity.remove", &json!({"name": "Gate"}))?;
    let gone = agent.call("editor.entity.get", &json!({"name": "Gate"}))?;
    assert_eq!(gone["isError"], true, "{gone}");
    // What loses work waits for a person each time.
    agent.agreed(("editor.history.clear", &json!({})), false, person)?;
    let none_left = person("editor.edit.undo", "{}");
    let nothing = crate::command::codes::NOTHING_TO_UNDO.as_str();
    assert_eq!(none_left["error"]["code"], nothing, "{none_left}");
    agent.close()?;
    Ok(())
}

/// The image an agent takes of the window of the editor announced `at`, painted meanwhile.
fn sees(at: &Path) -> Result<([u8; 3], [u32; 2]), Box<dyn std::error::Error>> {
    // Covered, the window shows nothing: refused at once, and said.
    crate::display::say_nothing_shown();
    let mut agent = Agent::open(at)?;
    let whole = json!({"what": "window"});
    let covered = agent.ended("editor.capture", &whole)?;
    let code = &covered["structuredContent"]["result"]["error"];
    assert_eq!(code, t3dd_command::codes::UNAVAILABLE.as_str(), "{covered}");

    let most = u32::try_from(TEST_WAIT_LIMIT.as_millis()).unwrap_or(u32::MAX);
    crate::display::say_capture(None, (1_600, most));
    let asked = std::thread::spawn(move || {
        let taken = agent.ended("editor.capture", &whole);
        let _closed = agent.close();
        taken
    });
    let [red, green, blue] = PAINTED;
    let mut painted = PaintedWindow::default();
    let ended = until(|| {
        painted.turn(rgb(red, green, blue));
        asked.is_finished()
    });
    crate::display::say_nothing_shown();
    assert!(ended, "the capture ends");
    let taken = match asked.join() {
        Ok(taken) => taken?,
        Err(failed) => std::panic::resume_unwind(failed),
    };
    let blocks = taken["content"].as_array().into_iter().flatten();
    let mut images = blocks.filter(|block| block["type"] == "image");
    let image = images.next().ok_or_else(|| format!("an image: {taken}"))?;
    seen_in(image)
}
