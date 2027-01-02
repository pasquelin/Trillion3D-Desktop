//! The program `t3dd` from end to end (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12, §12): launched as a person
//! would, its folders of the user and its private folder those of the test; its answer read as
//! JSON, its exit status as §3.12.1 says it.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use serde_json::Value;
#[cfg(unix)]
use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_base::test_support::{Outcome, TestFolder};
use t3dd_cli::{cli_tree, leak_catalog};
use t3dd_engine::test_support::launch_arguments;

mod support;

use support::seen;
#[cfg(unix)]
use support::{alive, pid_written};

/// The program built for the tests.
const PROGRAM: &str = env!("CARGO_BIN_EXE_t3dd");

// The exit statuses of the terminal (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.1).
use t3dd_base::exit_status;
#[cfg(unix)]
use t3dd_command::{CALL_BY_NAME, JOB_WAIT};
use t3dd_settings::commands::commands::UserSetCommand;

/// Runs `t3dd` in `folder` with `words`, its private folder `folder/run`, `input` on its standard
/// input.
fn t3dd(folder: &Path, words: &[&str], input: &[u8]) -> std::io::Result<Output> {
    let mut child = launched(folder, words)?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input)?;
    }
    child.wait_with_output()
}

/// `t3dd` launched in `folder` with `words`, as [`t3dd`] runs it, left running.
fn launched(folder: &Path, words: &[&str]) -> std::io::Result<std::process::Child> {
    let runtime = folder.join("run");
    std::fs::create_dir_all(&runtime)?;
    let fact = format!("--fact=os.user_runtime_dir={}", runtime.display());
    let mut more = vec![fact.as_str()];
    more.extend_from_slice(words);
    let arguments = launch_arguments(folder, &folder.join("project"), &more);
    Command::new(PROGRAM)
        .args(&arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

/// The stream of errors closed by its reader: the message is lost, and the tool ends by the status of
/// its refusal. Fault seen failing: the message written by `eprintln!`, which panics.
#[test]
fn a_message_no_one_reads_does_not_change_the_status() {
    let Ok((reader, writer)) = std::io::pipe() else {
        panic!("a pipe is made");
    };
    drop(reader);
    let ended = Command::new(PROGRAM)
        .args(["serve", "--launch", "a-host"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(writer)
        .status();
    assert_eq!(
        ended.ok().and_then(|status| status.code()),
        Some(i32::from(exit_status::USAGE))
    );
}

/// How `child` ended, once it did within the wait of a test; `None` when it still runs.
fn ended(child: &mut std::process::Child) -> Option<std::process::ExitStatus> {
    let mut ended = None;
    let _seen = seen(&mut || {
        ended = child.try_wait().ok().flatten();
        ended.is_some()
    });
    ended
}

/// One request of HTTP/1.1 to `address`, its status line and its body.
fn request(address: &str, head: &str, body: &str) -> std::io::Result<(String, String)> {
    let written = format!(
        "{head}\r\nHost: {address}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    Ok(status_and_body(&exchange(address, &written)?))
}

/// Fixed (test): how long a raw exchange waits for the server to close the connection.
const EXCHANGE_WAIT: Duration = Duration::from_secs(5);

/// `written` sent as it is to `address`, and all the server answered until it closed the
/// connection, within [`EXCHANGE_WAIT`].
fn exchange(address: &str, written: &str) -> std::io::Result<String> {
    use std::io::Read;
    let mut stream = std::net::TcpStream::connect(address)?;
    stream.write_all(written.as_bytes())?;
    stream.set_read_timeout(Some(EXCHANGE_WAIT))?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    Ok(answer)
}

/// The status line and the body of an answer of HTTP/1.1.
fn status_and_body(answer: &str) -> (String, String) {
    let status = answer.lines().next().unwrap_or_default().to_owned();
    let body = answer
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_owned())
        .unwrap_or_default();
    (status, body)
}

/// A server `t3dd serve --http` launched in `folder` with `more` before `serve`, its address and
/// its token once it announced itself; stopped when dropped.
struct Server {
    child: std::process::Child,
    address: String,
    token: String,
    announcement: std::path::PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _killed = self.child.kill();
        let _ended = self.child.wait();
    }
}

/// Launches `t3dd <more> serve --http` in `folder` and waits for its announcement.
fn server(folder: &Path, more: &[&str]) -> Result<Server, Box<dyn std::error::Error>> {
    let mut words = more.to_vec();
    words.extend(["serve", "--http"]);
    let child = launched(folder, &words)?;
    let dir = folder
        .join("run")
        .join(t3dd_user_folders::ENGINE_USER_FOLDER);
    let announcement = dir.join(t3dd_cli::tool_announcement_file_name(child.id()));
    let mut read = None;
    let _seen = seen(&mut || {
        read = std::fs::read(&announcement).ok();
        read.is_some()
    });
    let mut server = Server {
        child,
        address: String::new(),
        token: String::new(),
        announcement,
    };
    let read = read.ok_or("the server never announced itself")?;
    let announced: Value = serde_json::from_slice(&read)?;
    server.address = announced["address"]
        .as_str()
        .ok_or("no address")?
        .to_owned();
    server.token =
        std::fs::read_to_string(dir.join(t3dd_cli::tool_token_file_name(server.child.id())))?;
    Ok(server)
}

/// `t3dd serve --http` serves a command over HTTP to whom gives its token, and no one else.
#[test]
fn the_server_of_http_serves_a_command_to_its_token_only() -> Outcome {
    let folder = TestFolder::new("cli-terminal-http");
    let server = server(folder.path(), &[])?;
    let (address, token) = (&server.address, &server.token);
    let (status, _) = request(address, "POST /v1/commands/http.status HTTP/1.1", "{}")?;
    assert!(status.contains("401"), "{status}");
    let (status, body) = request(
        address,
        &format!("POST /v1/commands/http.status HTTP/1.1\r\nAuthorization: Bearer {token}"),
        "{}",
    )?;
    assert!(status.contains("200"), "{status}");
    let envelope: Value = serde_json::from_str(&body)?;
    assert_eq!(envelope["result"]["on"], true, "{envelope}");
    let (status, _) = request(
        address,
        &format!(
            "POST /v1/commands/http.status HTTP/1.1\r\nAuthorization: Bearer {token}\r\nOrigin: http://a.page"
        ),
        "{}",
    )?;
    assert!(status.contains("403"), "{status}");
    Ok(())
}

/// A parameter beside `dry_run` is refused `400`: never a call made for real when a dry run was
/// asked (C8).
#[test]
fn a_dry_run_with_another_parameter_is_refused() -> Outcome {
    let folder = TestFolder::new("cli-terminal-dry-run");
    let server = server(folder.path(), &[])?;
    let (status, _) = request(
        &server.address,
        &format!(
            "POST /v1/commands/http.status?dry_run=true&x=1 HTTP/1.1\r\nAuthorization: Bearer {}",
            server.token
        ),
        "{}",
    )?;
    assert!(status.contains("400"), "{status}");
    Ok(())
}

/// A connection of HTTP, read-only by its scopes, cannot launch a program through a call by
/// name: the gate of the registry judges the command named, by the scopes of HTTP (C2).
#[test]
fn a_surface_cannot_reach_a_command_it_is_not_granted_by_name() -> Outcome {
    let folder = TestFolder::new("cli-terminal-scopes");
    let server = server(folder.path(), &["--set", r#"http.grants=["observe"]"#])?;
    let (status, body) = request(
        &server.address,
        &format!(
            "POST /v1/commands/command.call HTTP/1.1\r\nAuthorization: Bearer {}",
            server.token
        ),
        r#"{"name":"host.launch","args":{"program":"/bin/sh","host_args":[]}}"#,
    )?;
    assert!(status.contains("200"), "{status}");
    let envelope: Value = serde_json::from_str(&body)?;
    assert_eq!(envelope["status"], "failed", "{envelope}");
    assert_eq!(
        envelope["error"]["code"], "command.permission_denied",
        "{envelope}"
    );
    assert!(envelope["result"].is_null(), "{envelope}");
    Ok(())
}

/// `http.disable` called through the server itself ends: its announcement goes, and the tool
/// still stops in order on a stop signal (B1).
#[cfg(unix)]
#[test]
fn http_disable_through_the_server_itself_ends() -> Outcome {
    let folder = TestFolder::new("cli-terminal-disable");
    let mut server = server(
        folder.path(),
        &["--set", r#"http.grants=["observe","control","admin"]"#],
    )?;
    // The server stops while it answers: the answer comes whole all the same.
    let (status, body) = request(
        &server.address,
        &format!(
            "POST /v1/commands/http.disable HTTP/1.1\r\nAuthorization: Bearer {}",
            server.token
        ),
        "{}",
    )?;
    assert!(status.contains("200"), "{status} {body}");
    let envelope: Value = serde_json::from_str(&body)?;
    assert_eq!(envelope["status"], "done", "{envelope}");
    let gone = seen(&mut || !server.announcement.exists());
    assert!(gone, "the announcement of the server stays");
    let pid = server.child.id().to_string();
    let signalled = Command::new("kill").args(["-TERM", &pid]).status()?;
    assert!(signalled.success());
    assert_eq!(
        ended(&mut server.child).and_then(|status| status.code()),
        Some(0),
        "the tool did not end"
    );
    Ok(())
}

/// A project made by a call of the terminal, without an editor; a second one of its name is refused
/// and nothing of the first is written over.
#[test]
fn a_project_is_made_without_an_editor() -> Outcome {
    let folder = TestFolder::new("cli_project_create");
    let parent = folder.path().display().to_string();
    let words = [
        "--json", "project", "create", "--name", "Castle", "--folder", &parent,
    ];
    let made = t3dd(folder.path(), &words, b"")?;
    assert_eq!(status(&made), Some(exit_status::DONE), "{made:?}");
    let answer: Value = serde_json::from_slice(&made.stdout)?;
    let castle = folder.path().join("Castle");
    assert!(answer.to_string().contains("Castle"), "{answer}");
    let scene = castle.join(t3dd_project_settings::FIRST_SCENE);
    let written = std::fs::read_to_string(&scene)?;
    assert!(castle.join(".gitignore").is_file());
    let again = t3dd(folder.path(), &words, b"")?;
    assert_ne!(status(&again), Some(exit_status::DONE));
    let said = String::from_utf8_lossy(&again.stdout).into_owned();
    assert!(said.contains("project.already_exists"), "{said}");
    assert_eq!(std::fs::read_to_string(&scene)?, written);
    Ok(())
}

/// `t3dd mcp --help` gives its help and ends in success; `serve` refuses a word it does not
/// know (A2).
#[test]
fn the_entry_points_read_their_own_options() -> Outcome {
    let folder = TestFolder::new("cli-terminal-entry");
    let help = t3dd(folder.path(), &["mcp", "--help"], b"")?;
    assert_eq!(status(&help), Some(exit_status::DONE), "{help:?}");
    assert!(String::from_utf8_lossy(&help.stdout).contains("--launch"));
    let typo = t3dd(folder.path(), &["serve", "--htpp"], b"")?;
    assert_eq!(status(&typo), Some(exit_status::USAGE), "{typo:?}");
    Ok(())
}

/// Without a host, a command no registry of the tool knows, called by its name, says how to
/// reach a host, with the status of the link (A10).
#[test]
fn a_call_by_name_of_a_host_without_a_host_says_how_to_reach_one() -> Outcome {
    let folder = TestFolder::new("cli-terminal-no-host-call");
    let output = t3dd(folder.path(), &["call", "frame.step", "--json"], b"")?;
    assert_eq!(status(&output), Some(exit_status::LINK), "{output:?}");
    let envelope: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(envelope["error"]["code"], "host.none", "{envelope}");
    Ok(())
}

/// The status of an output, as a byte.
fn status(output: &Output) -> Option<u8> {
    output
        .status
        .code()
        .and_then(|code| u8::try_from(code).ok())
}

/// `t3dd hosts` lists the hosts of the private folder: none here.
#[test]
fn the_tool_lists_the_hosts_of_its_private_folder() -> Outcome {
    let folder = TestFolder::new("cli-terminal-hosts");
    let output = t3dd(folder.path(), &["hosts", "--json"], b"")?;
    assert_eq!(status(&output), Some(exit_status::DONE), "{output:?}");
    let envelope: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(envelope["status"], "done");
    assert_eq!(envelope["result"]["hosts"], Value::Array(Vec::new()));
    let listed = envelope["result"]["folder"].as_str().unwrap_or_default();
    assert!(
        listed.starts_with(&folder.path().join("run").display().to_string()),
        "{listed}"
    );
    Ok(())
}

/// A command of a host, and no host: the call says how to launch or reach one, with the status
/// of the link.
#[test]
fn a_command_of_a_host_without_a_host_says_how_to_reach_one() -> Outcome {
    let folder = TestFolder::new("cli-terminal-no-host");
    let output = t3dd(folder.path(), &["frame", "step"], b"")?;
    assert_eq!(status(&output), Some(exit_status::LINK), "{output:?}");
    let envelope: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(envelope["error"]["code"], "host.none", "{envelope}");
    assert_eq!(envelope["error"]["hint_command"], "host.list", "{envelope}");
    Ok(())
}

/// The bridge of MCP serves the commands of the tool without a host.
#[test]
fn the_bridge_of_mcp_serves_the_tools_commands() -> Outcome {
    let folder = TestFolder::new("cli-terminal-mcp");
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"command.call","arguments":{"name":"host.list","args":{}}}}"#,
        "\n"
    );
    let output = t3dd(folder.path(), &["mcp"], input.as_bytes())?;
    assert_eq!(status(&output), Some(exit_status::DONE), "{output:?}");
    let answered = String::from_utf8_lossy(&output.stdout);
    let call = answered
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|message| message["id"] == 1)
        .ok_or("no answer to the call")?;
    assert_eq!(
        call["result"]["structuredContent"]["status"], "done",
        "{call}"
    );
    Ok(())
}

/// The build of the shaders is served by the tool as its other commands are: the terminal lists the
/// sources of the project the line names, the bridge of MCP calls the same command, and the manual
/// of UTCP names it. Faults: its set left out of the program; the folder of the tool read instead
/// of that of the project.
#[test]
fn the_build_of_the_shaders_is_served_on_the_three_surfaces() -> Outcome {
    let folder = TestFolder::new("cli-terminal-shader-build");
    let shaders = folder.path().join("project/shaders");
    std::fs::create_dir_all(&shaders)?;
    std::fs::write(shaders.join("fill.slang"), "// A source.\n")?;
    std::fs::write(
        shaders.join("manifest.toml"),
        "[[structure]]\nname = \"Fill\"\nsource = \"fill.slang\"\n",
    )?;
    let words = ["shader_build", "source", "list", "--json"];
    let output = t3dd(folder.path(), &words, b"")?;
    assert_eq!(status(&output), Some(exit_status::DONE), "{output:?}");
    let envelope: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(
        envelope["result"]["sources"][0]["source"], "shaders/fill.slang",
        "{envelope}"
    );
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"command.call","arguments":{"name":"shader_build.source.list","args":{}}}}"#,
        "\n"
    );
    let output = t3dd(folder.path(), &["mcp"], input.as_bytes())?;
    let answered = String::from_utf8_lossy(&output.stdout);
    let call = answered
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|message| message["id"] == 1)
        .ok_or("no answer to the call")?;
    let content = &call["result"]["structuredContent"];
    assert!(content["status"].is_string(), "{call}");
    assert_ne!(content["status"], "failed", "{call}");
    let server = server(folder.path(), &[])?;
    let (status, manual) = request(
        &server.address,
        &format!(
            "GET /utcp HTTP/1.1\r\nAuthorization: Bearer {}",
            server.token
        ),
        "",
    )?;
    assert!(status.contains("200"), "{status}");
    let manual: Value = serde_json::from_str(&manual)?;
    let named = manual["tools"].as_array().is_some_and(|tools| {
        tools
            .iter()
            .any(|tool| tool["name"] == "shader_build.source.list")
    });
    assert!(named, "the manual names the command");
    // Its templates of HTTP carry what tells this reader from another (request 302).
    let sessions = manual["tools"].as_array().map_or(0, |tools| {
        let headers =
            |tool: &Value| tool["tool_call_template"]["headers"]["T3dd-Session"].is_string();
        tools.iter().filter(|tool| headers(tool)).count()
    });
    assert!(sessions > 0, "no template tells its client");
    Ok(())
}

/// The manual holds the secret of its reader: its answer asks every cache to keep nothing (issue
/// request 302). Fault this test is made to see: the header left out.
#[test]
fn the_manual_and_its_secret_are_kept_in_no_cache() -> Outcome {
    let folder = TestFolder::new("cli-terminal-manual-no-cache");
    let server = server(folder.path(), &[])?;
    let (address, token) = (&server.address, &server.token);
    let answer = exchange(
        address,
        &format!(
            "GET /utcp HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        ),
    )?;
    let (head, manual) = answer.split_once("\r\n\r\n").ok_or("an answer")?;
    assert!(manual.contains("T3dd-Session"), "{head}");
    let kept_nowhere = head
        .lines()
        .any(|line| line.eq_ignore_ascii_case("cache-control: no-store"));
    assert!(kept_nowhere, "{head}");
    Ok(())
}

/// A script calls a command that waits for a person: nothing is done, and its answer, in JSON or for a
/// person, says to call again from a terminal. Fault this test is made to see: the token of the request,
/// or the command that approves it, left in the answer, dead as the tool ends.
#[test]
fn a_call_no_one_can_confirm_gives_no_dead_token() -> Outcome {
    let folder = TestFolder::new("cli-terminal-no-dead-token");
    for shown in ["json", "human"] {
        let output = format!("--set=cli.output={shown}");
        let words = [output.as_str(), "shader_build", "job_cache", "clear"];
        let output = t3dd(folder.path(), &words, b"")?;
        assert_eq!(status(&output), Some(exit_status::REFUSED), "{output:?}");
        let answer = String::from_utf8_lossy(&output.stdout);
        assert!(answer.contains("command.needs_confirmation"), "{answer}");
        assert!(answer.contains("from a terminal"), "{answer}");
        for dead in ["token", "t3dd confirm", "confirmation.approve"] {
            assert!(!answer.contains(dead), "{dead}: {answer}");
        }
    }
    Ok(())
}

/// Every command of the catalogue of the tool is a subcommand of the terminal, under its domain
/// (§3.12.1); the other way, every subcommand a command of the catalogue or a word of the terminal,
/// is checked inside the crate on the three compositions (`parity_terminal`).
#[test]
#[ignore = "run by the command-parity step"]
fn parity_terminal_to_catalog() -> Outcome {
    let folder = TestFolder::new("cli-terminal-parity");
    let output = t3dd(
        folder.path(),
        &[
            "call",
            "command.get_catalog",
            "--args",
            r#"{"format":"full"}"#,
            "--json",
        ],
        b"",
    )?;
    assert_eq!(status(&output), Some(exit_status::DONE), "{output:?}");
    let envelope: Value = serde_json::from_slice(&output.stdout)?;
    let text = envelope["result"]["catalog"]
        .as_str()
        .ok_or("no catalogue")?;
    let catalog = leak_catalog(text.as_bytes());
    let names: Vec<&str> = catalog["commands"]
        .as_array()
        .ok_or("no commands")?
        .iter()
        .filter_map(|command| command["name"].as_str())
        .collect();
    let tree = cli_tree(catalog);
    for name in &names {
        // A domain named as an entry point of the process keeps its commands under `call`.
        if ENTRY_POINTS.contains(&name.split('.').next().unwrap_or_default()) {
            continue;
        }
        let mut node = &tree;
        for word in name.split('.') {
            node = node
                .find_subcommand(word)
                .ok_or_else(|| format!("{name} is not a subcommand of the terminal"))?;
        }
    }
    Ok(())
}

/// Fixed (test): the entry points of the process (`t3dd mcp`, `t3dd serve`), whose domains the
/// terminal reaches by `call` (§3.12.1).
const ENTRY_POINTS: [&str; 2] = ["mcp", "serve"];

/// `engine.stop`, which the tool hears through no signal of its own, ends `t3dd serve` all the
/// same, in success: what the server waits for ends with the stop of the host (A4).
#[test]
fn engine_stop_ends_the_server() -> Outcome {
    let folder = TestFolder::new("cli-terminal-engine-stop");
    let mut server = server(
        folder.path(),
        &["--set", r#"http.grants=["observe","control","admin"]"#],
    )?;
    let (status, body) = request(
        &server.address,
        &format!(
            "POST /v1/commands/engine.stop HTTP/1.1\r\nAuthorization: Bearer {}",
            server.token
        ),
        "{}",
    )?;
    assert!(status.contains("200"), "{status} {body}");
    assert_eq!(
        ended(&mut server.child).and_then(|status| status.code()),
        Some(0),
        "the tool did not end: {body}"
    );
    assert!(!server.announcement.exists());
    Ok(())
}

/// The catalogue of the provider of the test of Ctrl-C: one command of the tooling that writes.
#[cfg(unix)]
const TRIAL_COMMANDS: &str = r#"[{"name":"dev.trial.run","title":"dev.trial.run","summary":"dev.trial.run launches a grandchild and waits","effect":"persist","phase":"background","scope":"global","module":null,"undo":"none","idempotent":false,"connection_state":false,"admin":false,"alloc_free":false,"play":"none","requires":[],"errors":[],"examples":[{"args":{},"result":null}],"since":1,"input_schema":{"type":"object","properties":{}},"result_schema":{"type":"object"},"hints":{"readOnlyHint":false}}]"#;

/// The provider of the test of Ctrl-C, run as `cargo xtask` would be (`<program> xtask …`): its
/// catalogue, or a call that launches a grandchild, says its number, and waits for it.
#[cfg(unix)]
const TRIAL_PROVIDER: &str = r#"#!/bin/sh
here=$(dirname "$0")
case "$2" in
  catalog) cat "$here/catalogue.json" ;;
  call) sleep 600 & echo $! > "$here/grandchild.pid"; wait ;;
esac
"#;

/// The signal of `kill` that stops the tool as Ctrl-C does: `-INT`, unless the launcher of the
/// tests ignores `SIGINT` (a command started in the background by a shell without a terminal,
/// `nohup`) — every program it launches then keeps it ignored, the tool too by design, and no
/// Ctrl-C reaches it —; `-TERM` then, which the tool always hears, by the same way. Read by a shell
/// that sends `SIGINT` to itself: it ends by it, or lives on.
#[cfg(unix)]
fn ctrl_c_signal() -> std::io::Result<&'static str> {
    let probe = Command::new("/bin/sh")
        .args(["-c", "kill -INT $$; exit 0"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    Ok(if probe.success() { "-TERM" } else { "-INT" })
}

/// `tool` sent Ctrl-C ([`ctrl_c_signal`]), then waited for: ended within the wait of a test, or
/// killed and refused.
#[cfg(unix)]
fn interrupt_and_wait(tool: &mut std::process::Child) -> Outcome {
    let interrupted = Command::new("kill")
        .args([ctrl_c_signal()?, &tool.id().to_string()])
        .status()?;
    assert!(interrupted.success());
    if ended(tool).is_none() {
        let _killed = tool.kill();
        let _reaped = tool.wait();
        return Err("the tool did not end after Ctrl-C".into());
    }
    Ok(())
}

/// Ctrl-C while `--launch` waits for the host to announce itself: the launch is given up, the
/// program launched stopped, and the tool ends at once, long before its wait would end.
#[cfg(unix)]
#[test]
fn ctrl_c_gives_up_a_launch_and_stops_its_host() -> Outcome {
    let folder = TestFolder::new("cli-term-launch-stop");
    let pid_file = folder.path().join("host.pid");
    let script = r#"echo $$ > "$0"; exec sleep 600"#;
    let pid_path = pid_file.display().to_string();
    // A wait for the announcement far past the wait of the test.
    let mut tool = launched(
        folder.path(),
        &[
            "--set",
            "cli.call_timeout_ms=3600000",
            "--launch",
            "/bin/sh",
            "hosts",
            "--",
            "-c",
            script,
            &pid_path,
        ],
    )?;
    let Some(mut host) = pid_written(&pid_file) else {
        panic!("the program launched never started");
    };
    interrupt_and_wait(&mut tool)?;
    assert!(host.gone(), "the program launched outlives the tool");
    Ok(())
}

/// Ctrl-C while a federated call runs: the tool closes the transport of its provider, waits for
/// the end of the tree of the call, then ends; no process of the tree lives after it (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
#[cfg(unix)]
#[test]
fn ctrl_c_stops_the_tree_of_a_federated_call() -> Outcome {
    use std::io::BufRead;
    use std::os::unix::fs::PermissionsExt as _;
    let folder = TestFolder::new("cli-terminal-ctrl-c");
    let repo = folder.path().join("repo");
    std::fs::create_dir_all(repo.join("xtask"))?;
    std::fs::write(repo.join("xtask").join("Cargo.toml"), b"")?;
    let provider = folder.path().join("provider.sh");
    std::fs::write(&provider, TRIAL_PROVIDER)?;
    std::fs::set_permissions(&provider, std::fs::Permissions::from_mode(0o755))?;
    std::fs::write(
        folder.path().join("catalogue.json"),
        format!(
            r#"{{"format":"{}","api_level":{},"fingerprint":"trial","texts":"present","modules":[],"commands":{TRIAL_COMMANDS}}}"#,
            t3dd_command::CATALOG_FORMAT,
            t3dd_command::API_LEVEL
        ),
    )?;
    let program = format!("project.cargo.program={}", provider.display());
    let runtime = folder.path().join("run");
    std::fs::create_dir_all(&runtime)?;
    let fact = format!("--fact=os.user_runtime_dir={}", runtime.display());
    let arguments = launch_arguments(
        folder.path(),
        &folder.path().join("project"),
        &[
            &fact,
            "--set",
            &program,
            "--grant",
            "control,persist,admin",
            "mcp",
        ],
    );
    let mut tool = Command::new(PROGRAM)
        .args(&arguments)
        .current_dir(&repo)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = tool.stdin.take().ok_or("no input")?;
    let output = tool.stdout.take().ok_or("no output")?;
    let (told, lines) = std::sync::mpsc::channel::<Value>();
    let _reading = std::thread::spawn(move || {
        for line in std::io::BufReader::new(output)
            .lines()
            .map_while(Result::ok)
        {
            if let Ok(message) = serde_json::from_str::<Value>(&line) {
                let _sent = told.send(message);
            }
        }
    });
    let mut send = |line: String| -> std::io::Result<()> {
        input.write_all(line.as_bytes())?;
        input.write_all(b"\n")
    };
    let answer_of = |id: u64| -> Result<Value, String> {
        loop {
            let message = lines
                .recv_timeout(TEST_WAIT_LIMIT)
                .map_err(|_| format!("no answer {id}"))?;
            if message["id"] == id {
                return Ok(message["result"]["structuredContent"].clone());
            }
        }
    };
    let by_name = |id: u64, name: &str, args: Value| {
        serde_json::json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":CALL_BY_NAME,"arguments":{"name":name,"args":args}}})
        .to_string()
    };
    send(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#.to_owned())?;
    send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_owned())?;
    send(by_name(
        1,
        "command.provider.enable",
        serde_json::json!({"provider":"dev"}),
    ))?;
    let enabled = answer_of(1)?;
    if let Some(job) = enabled["job"].as_str() {
        send(by_name(
            2,
            JOB_WAIT,
            serde_json::json!({"id": job, "wait_ms": 30_000}),
        ))?;
        let waited = answer_of(2)?;
        assert_eq!(waited["result"]["state"], "finished", "{waited}");
    }
    // A connection that saw the catalogue before the provider asks a person for its new
    // command: the call goes through the server of HTTP, whose sources open after it.
    send(by_name(3, "http.enable", serde_json::json!({})))?;
    let server = answer_of(3)?;
    let address = server["result"]["address"]
        .as_str()
        .ok_or_else(|| format!("no server: {server}"))?
        .to_owned();
    let token = std::fs::read_to_string(
        runtime
            .join(t3dd_user_folders::ENGINE_USER_FOLDER)
            .join(t3dd_cli::tool_token_file_name(tool.id())),
    )?;
    let (status, body) = request(
        &address,
        &format!("POST /v1/commands/dev.trial.run HTTP/1.1\r\nAuthorization: Bearer {token}"),
        "{}",
    )?;
    assert!(status.contains("200"), "{status}");
    let running: Value = serde_json::from_str(&body)?;
    assert_eq!(running["status"], "pending", "{running}");
    let pid_file = folder.path().join("grandchild.pid");
    let Some(mut grandchild) = pid_written(&pid_file) else {
        panic!("the provider never launched its grandchild");
    };
    assert!(alive(&grandchild.0));
    interrupt_and_wait(&mut tool)?;
    // Ended once the tree ended: the grandchild is gone.
    assert!(
        grandchild.gone(),
        "the grandchild of the federated call outlives the tool"
    );
    Ok(())
}

/// The status line of `answer` and the code of the error of its envelope.
fn refusal_of(answer: &(String, String)) -> (String, String) {
    let envelope: Value = serde_json::from_str(&answer.1).unwrap_or_default();
    (
        answer.0.clone(),
        envelope["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    )
}

/// A request without the token of the server is refused `401`, its envelope saying why.
#[test]
fn http_rejects_a_request_without_its_token() -> Outcome {
    let folder = TestFolder::new("cli-http-401");
    let server = server(folder.path(), &[])?;
    let (status, code) = refusal_of(&request(
        &server.address,
        "POST /v1/commands/http.status HTTP/1.1",
        "{}",
    )?);
    assert!(status.contains("401"), "{status}");
    assert_eq!(code, "http.unauthorized");
    Ok(())
}

/// A request of an origin not admitted is refused `403`, its envelope saying why.
#[test]
fn http_rejects_an_origin_not_admitted() -> Outcome {
    let folder = TestFolder::new("cli-http-403");
    let server = server(folder.path(), &[])?;
    let (status, code) = refusal_of(&request(
        &server.address,
        &format!(
            "POST /v1/commands/http.status HTTP/1.1\r\nAuthorization: Bearer {}\r\nOrigin: http://a.page",
            server.token
        ),
        "{}",
    )?);
    assert!(status.contains("403"), "{status}");
    assert_eq!(code, "http.forbidden");
    Ok(())
}

/// A body that does not come within `http.idle_timeout_ms` is refused `408`.
#[test]
fn http_rejects_a_body_that_does_not_come() -> Outcome {
    let folder = TestFolder::new("cli-http-408");
    let server = server(folder.path(), &["--set", "http.idle_timeout_ms=1000"])?;
    // A body of ten bytes announced, none sent.
    let head = format!(
        "POST /v1/commands/http.status HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nContent-Length: 10\r\n\r\n",
        server.address, server.token
    );
    let (status, code) = refusal_of(&status_and_body(&exchange(&server.address, &head)?));
    assert!(status.contains("408"), "{status}");
    assert_eq!(code, "http.body_timeout");
    Ok(())
}

/// A body longer than `mcp.max_message_bytes` is refused `413`, read no further.
#[test]
fn http_rejects_a_body_too_large() -> Outcome {
    let folder = TestFolder::new("cli-http-413");
    let server = server(folder.path(), &["--set", "mcp.max_message_bytes=65536"])?;
    let long = format!(r#"{{"padding":"{}"}}"#, "x".repeat(70_000));
    let (status, code) = refusal_of(&request(
        &server.address,
        &format!(
            "POST /v1/commands/http.status HTTP/1.1\r\nAuthorization: Bearer {}",
            server.token
        ),
        &long,
    )?);
    assert!(status.contains("413"), "{status}");
    assert_eq!(code, "http.body_too_large");
    Ok(())
}

/// A connection past `http.max_requests_per_s` in its second is refused `429`.
#[test]
fn http_rejects_a_connection_past_its_rate() -> Outcome {
    let folder = TestFolder::new("cli-http-429");
    // `http.max_requests_per_s` comes from the files of the person only.
    let written = t3dd(
        folder.path(),
        &[
            "call",
            UserSetCommand::NAME,
            "--args",
            r#"{"name":"http.max_requests_per_s","value":"1"}"#,
            "--json",
        ],
        b"",
    )?;
    assert_eq!(status(&written), Some(exit_status::DONE), "{written:?}");
    let server = server(folder.path(), &[])?;
    let one = |close: bool| {
        format!(
            "POST /v1/commands/http.status HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nContent-Length: 2\r\n{}\r\n{{}}",
            server.address,
            server.token,
            if close { "Connection: close\r\n" } else { "" }
        )
    };
    // Two requests on one connection, the second past the rate of the second.
    let answers = exchange(&server.address, &format!("{}{}", one(false), one(true)))?;
    assert!(answers.contains("429"), "{answers}");
    assert!(answers.contains("http.too_many_requests"), "{answers}");
    Ok(())
}

/// `mcp.get_client_config` gives the entry a client of MCP takes: the tool and `mcp`, with the
/// words that chose the private folder of this tool (its project, the folders of configuration and
/// of run of the person), without `--attach` when no host is served.
#[test]
fn the_configuration_of_a_client_of_mcp_is_given() -> Outcome {
    let folder = TestFolder::new("cli-terminal-client-config");
    let output = t3dd(
        folder.path(),
        &["call", "mcp.get_client_config", "--json"],
        b"",
    )?;
    assert_eq!(status(&output), Some(exit_status::DONE), "{output:?}");
    let envelope: Value = serde_json::from_slice(&output.stdout)?;
    let runtime = format!(
        "--fact=os.user_runtime_dir={}",
        folder.path().join("run").display()
    );
    let project = folder.path().join("project").display().to_string();
    let config_fact = format!(
        "--fact=os.user_config_dir={}",
        folder.path().join("config").display()
    );
    assert_eq!(
        envelope["result"]["args"],
        serde_json::json!(["mcp", "--project", project, config_fact, runtime]),
        "{envelope}"
    );
    let config: Value =
        serde_json::from_str(envelope["result"]["config"].as_str().unwrap_or("{}"))?;
    assert_eq!(
        config["mcpServers"][t3dd_mcp::SERVER_NAME]["type"],
        "stdio",
        "{config}"
    );
    // The form that launches a host for the client: the program made absolute against the
    // folder of the tool, and the host given the words of the same private folder after `--`.
    let output = t3dd(
        folder.path(),
        &[
            "call",
            "mcp.get_client_config",
            "--args",
            r#"{"launch_program": "hosts/p1-simulation"}"#,
            "--json",
        ],
        b"",
    )?;
    let envelope: Value = serde_json::from_slice(&output.stdout)?;
    let here = std::env::current_dir()?;
    let program = here.join("hosts/p1-simulation").display().to_string();
    assert_eq!(
        envelope["result"]["args"],
        serde_json::json!([
            "mcp",
            "--project",
            project,
            config_fact,
            runtime,
            "--launch",
            program,
            "--",
            "--project",
            project,
            config_fact,
            runtime
        ]),
        "{envelope}"
    );
    Ok(())
}

/// A build setting configured in the project, over a configuration that exists: the file comes back
/// as it was by the way back the answer names. A value outside its bounds, a setting of run time and
/// an option of a crate are refused, and write nothing. Faults this test is made to see: the
/// configuration written without its copy; a number out of bounds written.
#[test]
fn build_setting_set_restores_from_its_copy() -> Outcome {
    const NAME: &str = "profiling.zone_text_max_bytes";
    let folder = TestFolder::new("cli-build-setting");
    let file = folder.path().join("project/.cargo/config.toml");
    std::fs::create_dir_all(file.parent().ok_or("a folder")?)?;
    let before = "# The build of the castle.\n[build]\njobs = 2\n";
    std::fs::write(&file, before)?;
    let call = |name: &str, args: Value| -> Outcome<Value> {
        let output = t3dd(
            folder.path(),
            &["call", name, "--json", "--args", &args.to_string()],
            b"",
        )?;
        Ok(serde_json::from_slice(&output.stdout)?)
    };
    for (name, value) in [
        (NAME, "0"),
        (NAME, "many"),
        ("math.deterministic", "1"),
        ("setting.list_page_size", "50"),
        ("no.such_setting", "1"),
    ] {
        let answer = call(
            "project.build_setting.set",
            serde_json::json!({"name": name, "value": value}),
        )?;
        assert_eq!(answer["status"], "failed", "{name}={value}: {answer}");
    }
    assert_eq!(std::fs::read_to_string(&file)?, before);
    let answer = call(
        "project.build_setting.set",
        serde_json::json!({"name": NAME, "value": "512"}),
    )?;
    assert_eq!(answer["status"], "done", "{answer}");
    let written = std::fs::read_to_string(&file)?;
    assert!(written.starts_with(before), "{written}");
    assert!(
        written.contains("T3DD_PROFILING_ZONE_TEXT_MAX_BYTES = \"512\""),
        "{written}"
    );
    let listed = call("project.build_setting.list", serde_json::json!({}))?;
    let row = listed["result"]["settings"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["name"] == NAME))
        .ok_or_else(|| format!("no row: {listed}"))?;
    assert_eq!(row["configured"], "512", "{row}");
    let way_back = &answer["way_back"];
    let command = way_back["command"].as_str().ok_or("a way back")?;
    assert_eq!(command, t3dd_command::BACKUP_RESTORE);
    let restored = call(command, way_back["args"].clone())?;
    assert_eq!(restored["status"], "done", "{restored}");
    assert_eq!(std::fs::read_to_string(&file)?, before);
    Ok(())
}
