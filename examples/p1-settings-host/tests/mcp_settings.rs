//! The program `p1-settings-host` launched as a client of MCP launches it: a subprocess whose
//! standard input takes the requests and whose standard output gives the answers, one message of
//! JSON-RPC per line. Each test runs it on a project of its own, in the temporary folder of the
//! system, its folders of the user given as facts so that nothing of the person running the tests
//! is read or written; the program is always quit at the end of a test, and waited for. A test
//! waits for the messages of the program, never for a delay: the program answers a call as soon as
//! its loop is woken by the deposit.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{Value, json};
use t3dd_settings::Source;
use t3dd_settings::commands::DEV_USER_FOLDER;
use t3dd_settings::file::PLAYER_FILE_NAME;

/// Numbers the folders of the tests apart.
static FOLDERS: AtomicU64 = AtomicU64::new(0);

/// The version of the protocol the client asks.
const PROTOCOL: &str = "2025-06-18";

/// How long a test waits for a message before it says the program is stuck: a bound that only
/// stops a test that would never end, far past any answer, never a wait a test needs.
const STUCK: Duration = Duration::from_secs(120);

/// The name of the folder of the project, in the folder of a test.
const PROJECT_FOLDER: &str = "project";

/// A project of a test, removed at the end.
struct Project {
    root: PathBuf,
}

impl Project {
    /// The folder of the project.
    fn folder(&self) -> PathBuf {
        self.root.join(PROJECT_FOLDER)
    }

    /// The file of the player of the project, under the folder `folder` of the configuration
    /// folder of the user: one file per project, named by the folder of the project.
    fn player_file(&self, folder: &str) -> PathBuf {
        self.root
            .join("user")
            .join(folder)
            .join(PROJECT_FOLDER)
            .join(PLAYER_FILE_NAME)
    }

    /// A project whose file of settings holds `project_toml`, when given.
    fn new(project_toml: Option<&str>) -> Self {
        let project = Self {
            root: std::env::temp_dir().join(format!(
                "t3dd-settings-host-{}-{}",
                std::process::id(),
                FOLDERS.fetch_add(1, Ordering::Relaxed)
            )),
        };
        let settings = project.folder().join("settings");
        let made = ["user", "data", "cache"]
            .map(|folder| project.root.join(folder))
            .into_iter()
            .chain([settings.clone()]);
        for folder in made {
            if let Err(error) = std::fs::create_dir_all(folder) {
                panic!("the folder of a test is made: {error}");
            }
        }
        if let Some(text) = project_toml
            && let Err(error) = std::fs::write(settings.join("project.toml"), text)
        {
            panic!("the file of the project is written: {error}");
        }
        project
    }

    /// The arguments of a launch on this project, then `more`.
    fn arguments(&self, more: &[&str]) -> Vec<String> {
        let fact =
            |name: &str, folder: &Path| format!("--fact={name}={:?}", folder.display().to_string());
        let mut arguments = vec![
            String::from("--project"),
            self.folder().display().to_string(),
            fact("os.user_config_dir", &self.root.join("user")),
            fact("os.user_data_dir", &self.root.join("data")),
            fact("os.user_cache_dir", &self.root.join("cache")),
            // No reading of the pressure: no timer wakes the loop, only the calls deposited.
            String::from("--set"),
            String::from("memory.pressure.poll_interval_ms=0"),
        ];
        arguments.extend(more.iter().map(|argument| (*argument).to_owned()));
        arguments
    }

    /// The command of the program on this project with `more`.
    fn command(&self, more: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_p1-settings-host"));
        command.args(self.arguments(more));
        command
    }

    /// The program launched on this project with `more`.
    fn launch(&self, more: &[&str]) -> Host {
        Host::spawn(self.command(more))
    }

    /// The program launched on this project with `more`, its working folder `working`.
    fn launch_in(&self, working: &Path, more: &[&str]) -> Host {
        let mut command = self.command(more);
        command.current_dir(working);
        Host::spawn(command)
    }

    /// Writes `text` into the file `name` of the folder of the test.
    fn write(&self, name: &str, text: &str) {
        if let Err(error) = std::fs::write(self.root.join(name), text) {
            panic!("the file of the test is written: {error}");
        }
    }
}

impl Host {
    /// Spawns `command`, its standard input, output and error piped to the test.
    fn spawn(mut command: Command) -> Self {
        let spawned = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(error) => panic!("the program starts: {error}"),
        };
        let (Some(input), Some(output), Some(mut errors)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            panic!("the program has its standard input, output and error");
        };
        // Its output read as it comes, its error kept whole: neither pipe ever fills.
        let (lines, lines_in) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else {
                    return;
                };
                if lines.send(line).is_err() {
                    return;
                }
            }
        });
        let errors_in = std::thread::spawn(move || {
            let mut text = String::new();
            let _read = errors.read_to_string(&mut text);
            text
        });
        Self {
            child,
            input: Some(input),
            lines_in,
            errors_in: Some(errors_in),
            next_id: 0,
            lines: Vec::new(),
            held: Vec::new(),
        }
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _removed = std::fs::remove_dir_all(&self.root);
    }
}

/// The program running, as its client sees it. Quit and waited for when dropped.
struct Host {
    child: Child,
    input: Option<ChildStdin>,
    /// The lines of its standard output, as they come.
    lines_in: Receiver<String>,
    /// Its standard error, read whole when it ends.
    errors_in: Option<JoinHandle<String>>,
    next_id: u64,
    /// Every line the program wrote on its standard output so far.
    lines: Vec<String>,
    /// The answers read while another was awaited, kept for their own reading.
    held: Vec<Value>,
}

impl Host {
    /// Writes `message` as one line.
    fn send(&mut self, message: &Value) {
        let Some(input) = self.input.as_mut() else {
            panic!("the input of the program is open");
        };
        if let Err(error) = writeln!(input, "{message}").and_then(|()| input.flush()) {
            panic!("the program reads its input: {error}");
        }
    }

    /// The next line of the standard output, as JSON; `None` at its end.
    fn read(&mut self) -> Option<Value> {
        match self.lines_in.recv_timeout(STUCK) {
            Ok(line) => {
                self.lines.push(line.clone());
                match serde_json::from_str(&line) {
                    Ok(value) => Some(value),
                    Err(error) => panic!("a line of the output is JSON: {error}: {line}"),
                }
            }
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => panic!("the program says nothing: it is stuck"),
        }
    }

    /// Sends the request `method` and returns its answer.
    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.ask(method, params);
        self.answer(id, method)
    }

    /// Sends the request `method` without waiting for its answer: its number.
    fn ask(&mut self, method: &str, params: Value) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }

    /// The answer of the request `id`, of the method `method`: kept already, or read now; the
    /// answers of other requests read meanwhile are kept for their own reading.
    fn answer(&mut self, id: u64, method: &str) -> Value {
        if let Some(rank) = self.held.iter().position(|held| held["id"] == json!(id)) {
            return self.held.swap_remove(rank);
        }
        while let Some(message) = self.read() {
            if message["id"] == json!(id) {
                return message;
            }
            if !message["id"].is_null() {
                self.held.push(message);
            }
        }
        panic!("{method} (request {id}): the output ended before its answer");
    }

    /// Opens the session of MCP.
    fn initialize(&mut self) -> Value {
        let answer = self.request(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL,
                "capabilities": {},
                "clientInfo": {"name": "mcp_settings", "version": "0"},
            }),
        );
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        answer
    }

    /// Calls the tool `name` with `arguments`: the envelope it answers.
    fn call(&mut self, name: &str, arguments: Value) -> Value {
        let answer = self.request("tools/call", json!({"name": name, "arguments": arguments}));
        answer["result"]["structuredContent"].clone()
    }

    /// Closes the input and waits for the program: its status, its standard error, and every
    /// line of its standard output.
    fn finish(mut self) -> (ExitStatus, String, Vec<String>) {
        drop(self.input.take());
        while self.read().is_some() {}
        let status = match self.child.wait() {
            Ok(status) => status,
            Err(error) => panic!("the program is waited for: {error}"),
        };
        let errors = self
            .errors_in
            .take()
            .and_then(|reading| reading.join().ok())
            .unwrap_or_default();
        (status, errors, std::mem::take(&mut self.lines))
    }
}

impl Drop for Host {
    /// The input closed, the program is waited for until its output ends, within `STUCK`: a
    /// stop that blocks is seen by every test. Past the bound, it is killed, never left.
    fn drop(&mut self) {
        drop(self.input.take());
        let ended = loop {
            match self.lines_in.recv_timeout(STUCK) {
                Ok(_) => {}
                Err(RecvTimeoutError::Disconnected) => break true,
                Err(RecvTimeoutError::Timeout) => break false,
            }
        };
        if !ended {
            let _killed = self.child.kill();
        }
        let _waited = self.child.wait();
        if !ended && !std::thread::panicking() {
            panic!("the program does not stop when its input ends");
        }
    }
}

/// A value the server wrote as a text of no trust (`«untrusted:…»`), as its text.
fn untrusted(value: &Value) -> String {
    let text = value.as_str().unwrap_or_default();
    text.strip_prefix("«untrusted:")
        .and_then(|rest| rest.strip_suffix('»'))
        .unwrap_or(text)
        .to_owned()
}

/// The names of the tools the server lists, every page.
fn tools(host: &mut Host) -> Vec<String> {
    let mut names = Vec::new();
    let mut cursor = Value::Null;
    loop {
        let params = if cursor.is_null() {
            json!({})
        } else {
            json!({"cursor": cursor})
        };
        let answer = host.request("tools/list", params);
        let listed = answer["result"]["tools"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        names.extend(
            listed
                .iter()
                .filter_map(|tool| tool["name"].as_str().map(str::to_owned)),
        );
        cursor = answer["result"]["nextCursor"].clone();
        if cursor.is_null() {
            return names;
        }
    }
}

/// The value and the position of `name`, as `setting.get` answers them.
fn get(host: &mut Host, name: &str) -> (String, String) {
    let envelope = host.call("setting.get", json!({"names": [name]}));
    let state = &envelope["result"]["states"][0];
    (untrusted(&state["value"]), untrusted(&state["position"]))
}

#[test]
fn mcp_lists_describes_and_reads_every_setting() {
    let project = Project::new(None);
    let mut host = project.launch(&[]);
    let opened = host.initialize();
    assert!(opened["result"]["protocolVersion"].is_string(), "{opened}");
    // The tools of the core of the surface, the commands of the settings reached through them.
    let tools = tools(&mut host);
    for tool in ["command.call", "command.describe", "command.search"] {
        assert!(tools.iter().any(|name| name == tool), "{tool} in {tools:?}");
    }
    for command in [
        "setting.list",
        "setting.describe",
        "setting.get",
        "engine.host.status",
    ] {
        let described = host.call("command.describe", json!({"name": command}));
        assert_eq!(described["status"], json!("done"), "{command}: {described}");
    }
    // Every page, at the size of a page the registry gives, each read whole.
    let mut names: Vec<String> = Vec::new();
    let mut cursor = Value::Null;
    loop {
        let listed = host.call("setting.list", json!({"cursor": cursor}));
        let page: Vec<String> = listed["result"]["rows"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|row| untrusted(&row["name"]))
            .collect();
        assert!(!page.is_empty(), "a page holds rows: {listed}");
        let read = host.call("setting.get", json!({"names": page}));
        let states = read["result"]["states"].as_array().map_or(0, Vec::len);
        assert_eq!(states, page.len(), "every setting listed is read: {read}");
        names.extend(page);
        cursor = listed["result"]["next"].clone();
        if cursor.is_null() {
            break;
        }
    }
    for name in [
        "name.max_bytes",
        "memory.arena.retention",
        "engine.service_only.lot_budget_us",
        "task.frame_workers",
        "frame.sim.catchup_span_ms",
        "mcp.concurrent_calls",
    ] {
        assert!(
            names.iter().any(|listed| listed == name),
            "{name} is listed"
        );
    }
    let described = host.call(
        "setting.describe",
        json!({"name": "engine.service_only.lot_budget_us"}),
    );
    assert_eq!(described["status"], json!("done"), "{described}");
    assert_eq!(untrusted(&described["result"]["default"]), "\"auto\"");
}

#[test]
fn mcp_write_refused_without_a_grant() {
    let project = Project::new(None);
    let mut host = project.launch(&[]);
    host.initialize();
    let refused = host.call(
        "setting.set",
        json!({"name": "name.max_bytes", "value": "200"}),
    );
    assert_eq!(
        refused["error"]["code"],
        json!("command.needs_confirmation"),
        "{refused}"
    );
    let described = host.call("setting.describe", json!({"name": "name.max_bytes"}));
    let default = untrusted(&described["result"]["default"]);
    assert_eq!(
        get(&mut host, "name.max_bytes").0,
        default,
        "the default kept"
    );
}

#[test]
fn mcp_written_setting_reads_back_with_its_source() {
    let project = Project::new(None);
    let mut host = project.launch(&["--grant", "control"]);
    host.initialize();
    let changed_lots = |host: &mut Host| {
        let status = host.call("engine.host.status", json!({}));
        assert_eq!(status["status"], json!("done"), "{status}");
        let counted = &status["result"]["changed_lots"];
        match counted.as_u64() {
            Some(count) => count,
            None => match counted.as_str().map(str::parse::<u64>) {
                Some(Ok(count)) => count,
                _ => panic!("changed_lots is a count: {status}"),
            },
        }
    };
    let before = changed_lots(&mut host);
    let written = host.call(
        "setting.set",
        json!({"name": "name.max_bytes", "value": "200"}),
    );
    assert_eq!(written["status"], json!("done"), "{written}");
    let (value, position) = get(&mut host, "name.max_bytes");
    assert_eq!(value, "200");
    assert_eq!(position, Source::Session.as_str());
    assert!(
        changed_lots(&mut host) > before,
        "the write changed a set in a lot"
    );
}

#[test]
fn project_file_checked_at_start() {
    let refused = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"name.max_bytes\" = 99999\n",
    ));
    let host = refused.launch(&["--set", "setting.strict_files=true"]);
    let (status, errors, lines) = host.finish();
    assert!(!status.success(), "a file refused stops the start");
    assert!(lines.is_empty(), "nothing is served: {lines:?}");
    assert!(errors.contains("engine.file_refused"), "{errors}");
    assert!(errors.contains("settings/project.toml"), "{errors}");
    let read = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"name.max_bytes\" = 100\n",
    ));
    let mut host = read.launch(&[]);
    host.initialize();
    let (value, position) = get(&mut host, "name.max_bytes");
    assert_eq!(value, "100");
    assert_eq!(position, Source::Project.as_str());
}

#[test]
fn a_server_that_cannot_start_says_why() {
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"task.max_dedicated_threads\" = 0\n",
    ));
    let host = project.launch(&[]);
    let (status, errors, lines) = host.finish();
    assert!(!status.success(), "a server that does not start fails");
    assert!(
        errors.contains("task.max_dedicated_threads"),
        "the refusal of the scheduler is said: {errors}"
    );
    assert!(!errors.contains("unwound"), "nothing unwound: {errors}");
    assert!(
        lines.is_empty(),
        "nothing on the standard output: {lines:?}"
    );
}

#[test]
fn stdout_holds_only_mcp_messages() {
    // A value out of its bounds, kept out without strict files: the start warns, on the
    // standard error.
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"name.max_bytes\" = 99999\n",
    ));
    let mut host = project.launch(&["--grant", "control"]);
    host.initialize();
    host.send(&json!("not a request"));
    let refused = host.read();
    assert!(
        refused.is_some_and(|message| message["error"].is_object()),
        "a message that is no request gets its error"
    );
    let _written = host.call(
        "setting.set",
        json!({"name": "journal.file", "value": "\"\""}),
    );
    let _status = host.call("engine.host.status", json!({}));
    let (status, errors, lines) = host.finish();
    assert!(status.success(), "{errors}");
    assert!(
        errors.contains("settings/project.toml"),
        "the warning goes to the standard error: {errors}"
    );
    assert!(!lines.is_empty());
    for line in &lines {
        let message: Value = match serde_json::from_str(line) {
            Ok(message) => message,
            Err(error) => panic!("{error}: {line}"),
        };
        assert_eq!(message["jsonrpc"], json!("2.0"), "{line}");
    }
}

#[test]
fn host_stops_when_input_ends() {
    let project = Project::new(None);
    let mut host = project.launch(&[]);
    host.initialize();
    // The folder of the checkpoints the registry holds, locked, while the program runs.
    let (folder, _) = get(&mut host, "job.checkpoint_dir");
    let checkpoints = match serde_json::from_str::<String>(&folder) {
        Ok(folder) => PathBuf::from(folder),
        Err(error) => panic!("job.checkpoint_dir is a text: {error}: {folder}"),
    };
    let entries = |folder: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(folder)
            .map(|read| {
                read.filter_map(|entry| entry.ok().map(|entry| entry.path()))
                    .collect()
            })
            .unwrap_or_default()
    };
    assert!(
        !entries(&checkpoints).is_empty(),
        "the registry holds its folder of checkpoints: {}",
        checkpoints.display()
    );
    // A call on its way when the input ends: it is answered, then the program returns.
    host.send(&json!({
        "jsonrpc": "2.0",
        "id": "last",
        "method": "tools/call",
        "params": {"name": "setting.get", "arguments": {"names": ["name.max_bytes"]}},
    }));
    let (status, errors, lines) = host.finish();
    assert!(status.success(), "{errors}");
    let answered = lines.iter().any(|line| {
        serde_json::from_str::<Value>(line).is_ok_and(|message| message["id"] == json!("last"))
    });
    assert!(answered, "the call on its way is answered: {lines:?}");
    // Seen before the folder of the test is removed: the registry ended with the program.
    let left = entries(&checkpoints);
    assert!(left.is_empty(), "nothing is left of the registry: {left:?}");
}

/// A file of settings of the session that sets `name.max_bytes` to `value`.
fn session_file(value: u32) -> String {
    format!("format = \"t3dd.settings.v1\"\n[values]\n\"name.max_bytes\" = {value}\n")
}

#[test]
fn a_session_file_of_the_working_folder_is_read() {
    let project = Project::new(None);
    project.write("relative.toml", &session_file(77));
    project.write("absolute.toml", &session_file(78));
    // The working folder as the program reads it: a link of the temporary folder followed.
    let working = match std::fs::canonicalize(&project.root) {
        Ok(working) => working,
        Err(error) => panic!("the folder of the test is read: {error}"),
    };
    let launch = |working: &Path, file: &str| {
        project.launch_in(
            working,
            &[
                "--set",
                "setting.strict_files=true",
                "--settings-file",
                file,
            ],
        )
    };
    let mut host = launch(&working, "./relative.toml");
    host.initialize();
    assert_eq!(
        get(&mut host, "name.max_bytes"),
        (String::from("77"), String::from(Source::Session.as_str()))
    );
    drop(host);
    let inside = working.join("absolute.toml").display().to_string();
    let mut host = launch(&working, &inside);
    host.initialize();
    assert_eq!(get(&mut host, "name.max_bytes").0, "78");
    drop(host);
    // Out of the working folder: refused, the folder it is compared to named.
    let outside = working.join(PROJECT_FOLDER);
    let (status, errors, _) = launch(&outside, &inside).finish();
    assert!(!status.success(), "{errors}");
    assert!(
        errors.contains(&format!("working folder `{}`", outside.display())),
        "{errors}"
    );
}

#[test]
fn the_project_named_dot_keeps_the_file_of_the_player() {
    let project = Project::new(None);
    let folder = project.folder();
    // `--project .` after the absolute one: the last given wins.
    let mut host = project.launch_in(&folder, &["--project", ".", "--grant", "persist,control"]);
    host.initialize();
    // The setting says the folder the host takes: absolute, named as the folder of the project.
    let (given, _) = get(&mut host, "engine.project_dir");
    let taken = serde_json::from_str::<String>(&given).unwrap_or_default();
    let taken = std::path::Path::new(&taken);
    assert!(taken.is_absolute(), "{given}");
    assert_eq!(taken.file_name(), folder.file_name(), "{given}");
    let written = host.call(
        "setting.user.set",
        json!({"name": "setting.list_page_size", "value": "42"}),
    );
    assert_eq!(written["status"], json!("done"), "{written}");
    let (status, errors, _) = host.finish();
    assert!(status.success(), "{errors}");
    // The file of the player of the project, named by its folder, written at the stop.
    let file = project.player_file(DEV_USER_FOLDER);
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(
        text.contains("setting.list_page_size"),
        "{}: {text}",
        file.display()
    );
}

#[test]
fn a_host_without_a_folder_of_configuration_has_no_file_of_the_player() {
    let project = Project::new(None);
    // A system that gives no folder of configuration: no place, nothing to read, even strict.
    let mut host = project.launch(&[
        "--fact",
        "os.user_config_dir=null",
        "--set",
        "setting.strict_files=true",
    ]);
    host.initialize();
    let (value, _) = get(&mut host, "setting.dev_user_dir");
    assert_eq!(value, "\"\"", "the rule gives no folder");
    let (status, errors, _) = host.finish();
    assert!(status.success(), "{errors}");
    assert!(
        !errors.contains("warning"),
        "nothing is said unreadable: {errors}"
    );
}

#[test]
fn the_folder_of_the_player_written_in_a_file_of_the_session_takes_effect() {
    let project = Project::new(None);
    project.write(
        "session.toml",
        "format = \"t3dd.settings.v1\"\n[values]\n\"setting.dev_user_dir\" = \"elsewhere\"\n",
    );
    let mut host = project.launch_in(
        &project.root,
        &[
            "--settings-file",
            "./session.toml",
            "--grant",
            "persist,control",
        ],
    );
    host.initialize();
    assert_eq!(get(&mut host, "setting.dev_user_dir").0, "\"elsewhere\"");
    let written = host.call(
        "setting.user.set",
        json!({"name": "setting.list_page_size", "value": "42"}),
    );
    assert_eq!(written["status"], json!("done"), "{written}");
    let (status, errors, _) = host.finish();
    assert!(status.success(), "{errors}");
    let file = project.player_file("elsewhere");
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(
        text.contains("setting.list_page_size"),
        "{}: {text}",
        file.display()
    );
}

#[test]
fn levels_given_that_the_topology_refuses_stop_the_start() {
    let project = Project::new(None);
    // More units available on the level than it has.
    let levels = "cpu.levels=[{\"name\":\"p\",\"available\":16,\"max\":8,\"l1d_bytes\":65536,\"l2_bytes\":4194304,\"cores_per_l2\":4}]";
    let host = project.launch(&["--fact", levels]);
    let (status, errors, lines) = host.finish();
    assert!(!status.success(), "the start stops: {errors}");
    assert!(errors.contains("engine.fact_invalid"), "{errors}");
    assert!(errors.contains("cpu.levels"), "{errors}");
    assert!(lines.is_empty(), "nothing is served: {lines:?}");
}

/// How long a read of events of the tests waits for its event: far past the lot that numbers it,
/// so that only a read never woken waits it whole.
const EVENT_WAIT_MS: u64 = 10_000;

/// The share of `EVENT_WAIT_MS` a read woken by its event is answered within: far before its
/// deadline, far past a lot of the loop.
const WOKEN_WITHIN_MS: u64 = EVENT_WAIT_MS / 2;

/// The program subscribed to `setting.changed` for its own connection: the topic is read, so
/// that its events are kept and numbered.
fn subscribed_to_setting_changed(host: &mut Host) {
    let subscribed = host.call("event.subscribe", json!({"topics": ["setting.changed"]}));
    assert_eq!(subscribed["status"], json!("done"), "{subscribed}");
}

/// The events of `setting.changed` the envelope of an answer of `event.read` gives.
fn events_read(envelope: &Value) -> Vec<Value> {
    assert_eq!(envelope["status"], json!("done"), "{envelope}");
    envelope["result"]["events"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|event| untrusted(&event["topic"]) == "setting.changed")
        .collect()
}

/// A write of a setting, then a read of `setting.changed`: the loop of the host sorted its event,
/// and the read gives it (`docs/design/core.md` amendment 64 point 5). Fault posed: no sorter in
/// the loop → the read waits to its deadline and gives nothing.
#[test]
fn p1_settings_host_sees_setting_changed_through_event_read() {
    let project = Project::new(None);
    let mut host = project.launch(&["--grant", "control"]);
    host.initialize();
    subscribed_to_setting_changed(&mut host);
    let written = host.call(
        "setting.set",
        json!({"name": "name.max_bytes", "value": "200"}),
    );
    assert_eq!(written["status"], json!("done"), "{written}");
    // Waiting, should the read come before the end of the lot of the write: never in vain.
    let read = host.call(
        "event.read",
        json!({"topics": ["setting.changed"], "after": 0, "wait_ms": EVENT_WAIT_MS}),
    );
    assert_eq!(events_read(&read).len(), 1, "one event told: {read}");
}

/// Over MCP, end to end: a read of `setting.changed` that waits, then a write of a setting made
/// after it: the read is answered with the event of the write far before its deadline. The wake
/// of the endpoint after the sorting is proved, its fault posed, by the unit test of the loop
/// `a_waiting_event_read_is_served_before_its_deadline` (`crates/t3dd_engine/src/service_only/
/// tests.rs`): here, a round of the router that the answer of the write asks may come after the
/// sorting and serve the read as well.
#[test]
fn a_waiting_event_read_over_mcp_answers_with_the_write_made_after_it() {
    let project = Project::new(None);
    let mut host = project.launch(&["--grant", "control"]);
    host.initialize();
    subscribed_to_setting_changed(&mut host);
    let read = host.ask(
        "tools/call",
        json!({"name": "event.read", "arguments": {
            "topics": ["setting.changed"], "after": 0, "wait_ms": EVENT_WAIT_MS,
        }}),
    );
    let written_at = std::time::Instant::now();
    let written = host.call(
        "setting.set",
        json!({"name": "name.max_bytes", "value": "200"}),
    );
    assert_eq!(written["status"], json!("done"), "{written}");
    let answer = host.answer(read, "tools/call")["result"]["structuredContent"].clone();
    let waited = written_at.elapsed();
    assert_eq!(events_read(&answer).len(), 1, "one event told: {answer}");
    assert!(
        waited < Duration::from_millis(WOKEN_WITHIN_MS),
        "the read was answered after {waited:?}, at its deadline"
    );
}
