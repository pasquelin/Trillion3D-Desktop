//! The tool against a real host (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md, §3.9.2): the example `p1-simulation`, built for development with its module `link` on, launched
//! with the folders of a test; the tool `t3dd` attached to it by its announcement.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::OnceLock;

use serde_json::Value;
use t3dd_base::test_support::{Outcome, TestFolder};
use t3dd_command::{CALL_BY_NAME, RUN_BATCH, SESSION_INFO};
use t3dd_engine::EngineStopCommand;
use t3dd_engine::test_support::launch_arguments;

mod support;

#[cfg(unix)]
use support::pid_written;
use support::seen;

/// The program built for the tests.
const PROGRAM: &str = env!("CARGO_BIN_EXE_t3dd");
/// The host of the tests: the example of a game without a window.
const HOST_PACKAGE: &str = "p1-simulation";
/// The option that builds it for development, its module `link` on.
const HOST_FEATURE: &str = "t3dd-development";
/// The bound of a message of the host, by default (`link.max_message_bytes`, 64 MiB).
const HOST_BOUND: usize = 64 * 1024 * 1024;

/// The program of the host, built once for every test of this file.
fn host_program() -> Result<&'static Path, String> {
    static BUILT: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            let output = Command::new(env!("CARGO"))
                .args([
                    "build",
                    "--quiet",
                    "--message-format=json",
                    "-p",
                    HOST_PACKAGE,
                ])
                .args(["--features", HOST_FEATURE])
                .output()
                .map_err(|error| error.to_string())?;
            if !output.status.success() {
                return Err(String::from_utf8_lossy(&output.stderr).into_owned());
            }
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                .filter(|message| message["target"]["name"] == HOST_PACKAGE)
                .find_map(|message| message["executable"].as_str().map(PathBuf::from))
                .ok_or_else(|| "the host was built without a program".to_owned())
        })
        .as_ref()
        .map(PathBuf::as_path)
        .map_err(Clone::clone)
}

/// The arguments of a launch in `folder`: its folders of the user, its private folder
/// `folder/run`, then `more`.
fn arguments(folder: &Path, more: &[&str]) -> std::io::Result<Vec<String>> {
    let runtime = folder.join("run");
    std::fs::create_dir_all(&runtime)?;
    let fact = format!("--fact=os.user_runtime_dir={}", runtime.display());
    let mut all = vec![fact.as_str()];
    all.extend_from_slice(more);
    Ok(launch_arguments(folder, &folder.join("project"), &all))
}

/// The process numbers of the hosts announced in `dir` that answer.
fn answering_hosts(dir: &Path) -> std::io::Result<Vec<u64>> {
    let mut answering = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let file = entry?.path();
        if let Ok(announcement) = t3dd_link::HostAnnouncement::read(&file)
            && t3dd_link::answers(&announcement.transport)
        {
            answering.push(u64::from(announcement.pid));
        }
    }
    Ok(answering)
}

/// A host launched in `folder`, stopped when dropped.
struct Host(Child);

impl Drop for Host {
    fn drop(&mut self) {
        let _killed = self.0.kill();
        let _ended = self.0.wait();
    }
}

/// Launches the host in `folder` and waits for its announcement.
fn launch_host(folder: &Path) -> Result<Host, Box<dyn std::error::Error>> {
    let child = Command::new(host_program()?)
        .args(arguments(folder, &[])?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let announcement = folder
        .join("run")
        .join(t3dd_user_folders::ENGINE_USER_FOLDER)
        .join(t3dd_link::announcement_file_name(child.id()));
    let host = Host(child);
    if !seen(&mut || announcement.is_file()) {
        return Err("the host never announced itself".into());
    }
    Ok(host)
}

/// `t3dd mcp` in `folder` with `more` before it, `lines` on its input.
fn bridge(folder: &Path, more: &[&str], lines: &[String]) -> std::io::Result<Output> {
    let mut words: Vec<&str> = more.to_vec();
    words.push("mcp");
    let mut child = Command::new(PROGRAM)
        .args(arguments(folder, &words)?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut input) = child.stdin.take() {
        for line in lines {
            input.write_all(line.as_bytes())?;
            input.write_all(b"\n")?;
        }
    }
    child.wait_with_output()
}

/// The opening of a session of MCP at the revision 2025-11-25.
fn opening() -> [String; 2] {
    [
        r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#.to_owned(),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_owned(),
    ]
}

/// A call of `name` with `args` by `command.call`, numbered `id`.
fn call(id: u32, name: &str, args: &Value) -> String {
    serde_json::json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {"name": CALL_BY_NAME, "arguments": {"name": name, "args": args}},
    })
    .to_string()
}

/// The answer numbered `id` in `output`.
fn answer(output: &Output, id: u32) -> Option<Value> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|message| message["id"] == id)
}

/// A bound of MCP above the bound of the host is said once at the attach, both values given;
/// the host answers through the bridge.
#[test]
fn a_tool_bound_above_the_host_is_said_at_attach() -> Outcome {
    let folder = TestFolder::new("cli-host-bound-said");
    let _host = launch_host(folder.path())?;
    let above = (2 * HOST_BOUND).to_string();
    let set = format!("mcp.max_message_bytes={above}");
    let mut lines = opening().to_vec();
    lines.push(call(1, SESSION_INFO, &serde_json::json!({})));
    let output = bridge(folder.path(), &["--set", &set], &lines)?;
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("past the bound of the host"), "{said}");
    assert!(
        said.contains(&above) && said.contains(&HOST_BOUND.to_string()),
        "{said}"
    );
    let info = answer(&output, 1).ok_or("no answer")?;
    assert_eq!(
        info["result"]["structuredContent"]["result"]["host"], "game",
        "{info}"
    );
    Ok(())
}

/// A call longer than the host reads is refused by the tool before it is sent:
/// `command.limit_exceeded`, and the host still answers the next call.
#[test]
fn the_tool_refuses_before_sending_past_the_host_bound() -> Outcome {
    let folder = TestFolder::new("cli-host-bound-refused");
    let _host = launch_host(folder.path())?;
    let set = format!("mcp.max_message_bytes={}", 2 * HOST_BOUND);
    let long = "x".repeat(HOST_BOUND);
    let mut lines = opening().to_vec();
    lines.push(call(
        1,
        SESSION_INFO,
        &serde_json::json!({ "padding": long }),
    ));
    lines.push(call(2, SESSION_INFO, &serde_json::json!({})));
    let output = bridge(folder.path(), &["--set", &set], &lines)?;
    let refused = answer(&output, 1).ok_or("no answer to the long call")?;
    assert_eq!(
        refused["result"]["structuredContent"]["error"]["code"],
        "command.limit_exceeded",
        "{}",
        refused.to_string().chars().take(400).collect::<String>()
    );
    let next = answer(&output, 2).ok_or("no answer to the next call")?;
    assert_eq!(next["result"]["structuredContent"]["status"], "done");
    Ok(())
}

/// A bridge of MCP, read-only by default (`mcp.grants`), cannot have the host stop through a
/// batch nor through a call by name: the tool judges every command a relayed call holds, and a
/// class under confirmation asks for a person, never a refusal nor an effect (C2, C3); the host
/// still answers after.
#[test]
fn a_read_only_bridge_relays_no_change_through_what_a_call_holds() -> Outcome {
    let folder = TestFolder::new("cli-host-judged");
    let _host = launch_host(folder.path())?;
    let mut lines = opening().to_vec();
    let batch = serde_json::json!({ "steps": [{ "name": EngineStopCommand::NAME, "args": {} }] });
    lines.push(call(1, RUN_BATCH, &batch));
    lines.push(call(2, EngineStopCommand::NAME, &serde_json::json!({})));
    lines.push(call(3, SESSION_INFO, &serde_json::json!({})));
    let output = bridge(folder.path(), &[], &lines)?;
    for id in [1, 2] {
        let refused = answer(&output, id).ok_or("no answer")?;
        assert_eq!(
            refused["result"]["structuredContent"]["error"]["code"], "command.needs_confirmation",
            "{refused}"
        );
    }
    let info = answer(&output, 3).ok_or("no answer to the last call")?;
    assert_eq!(
        info["result"]["structuredContent"]["status"], "done",
        "{info}"
    );
    Ok(())
}

/// A host `t3dd mcp --launch` launched for its client is stopped when the client leaves, before
/// the tool ends: no host of the bridge outlives it (point 1 of the second review).
#[test]
fn a_host_launched_for_the_bridge_ends_with_it() -> Outcome {
    let folder = TestFolder::new("cli-host-launched-bridge");
    let program = host_program()?.display().to_string();
    let host_words = arguments(folder.path(), &[])?;
    let mut words = vec!["mcp", "--launch", program.as_str(), "--"];
    words.extend(host_words.iter().map(String::as_str));
    let mut child = Command::new(PROGRAM)
        .args(arguments(folder.path(), &words)?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut input) = child.stdin.take() {
        for line in opening() {
            input.write_all(line.as_bytes())?;
            input.write_all(b"\n")?;
        }
        input.write_all(call(1, SESSION_INFO, &serde_json::json!({})).as_bytes())?;
        input.write_all(b"\n")?;
    }
    let output = child.wait_with_output()?;
    let info = answer(&output, 1).ok_or("no answer from the host launched")?;
    assert_eq!(
        info["result"]["structuredContent"]["status"], "done",
        "{info}"
    );
    let dir = folder
        .path()
        .join("run")
        .join(t3dd_user_folders::ENGINE_USER_FOLDER);
    let answering = answering_hosts(&dir)?.len();
    assert_eq!(answering, 0, "a host of the bridge outlives the tool");
    Ok(())
}

/// `t3dd --launch <host> … -- <its arguments>` launches the host as a child of the tool, sends it
/// the call, writes its answer, and stops it before the tool ends (§3.12.1, Q-6). Unix alone: the
/// host is launched by `/bin/sh`, and its end read by `kill`.
#[cfg(unix)]
#[test]
fn a_host_launched_for_one_call_of_the_terminal_ends_with_it() -> Outcome {
    let folder = TestFolder::new("cli-host-term");
    let program = host_program()?.display().to_string();
    let host_words = arguments(folder.path(), &[])?;
    // The host started by a shell that writes its number, then becomes the host (`exec`).
    let pid_file = folder.path().join("host.pid").display().to_string();
    let mut words = vec![
        "--launch",
        "/bin/sh",
        "session",
        "info",
        "--json",
        "--",
        "-c",
        r#"echo $$ > "$0"; exec "$@""#,
        pid_file.as_str(),
        program.as_str(),
    ];
    words.extend(host_words.iter().map(String::as_str));
    let output = Command::new(PROGRAM)
        .args(arguments(folder.path(), &words)?)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()?;
    assert!(output.status.success(), "{output:?}");
    let envelope: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(envelope["status"], "done", "{envelope}");
    let dir = folder
        .path()
        .join("run")
        .join(t3dd_user_folders::ENGINE_USER_FOLDER);
    let answering = answering_hosts(&dir)?.len();
    assert_eq!(answering, 0, "the host launched outlives the tool");
    // Its process is gone, not only its announcement.
    let Some(mut host) = pid_written(Path::new(&pid_file)) else {
        panic!("the shell never wrote the number of the host");
    };
    assert!(
        host.gone(),
        "the process of the host launched outlives the tool"
    );
    Ok(())
}

/// `t3dd launch` runs `host.launch` as a job: the terminal waits for it by `job.wait` and writes
/// the host announced; the host then answers (point 8 of the conformity). What the terminal writes
/// is read through a pipe of the system, as a shell makes one: it ends with the terminal, while the
/// host still runs. Fault seen failing: under Windows, the streams of the terminal not replaced
/// (`own_streams`), the host keeps the pipe and the reading never ends (#160).
#[test]
fn a_host_launched_by_the_terminal_announces_itself_through_a_job() -> Outcome {
    let folder = TestFolder::new("cli-host-launch-job");
    let program = host_program()?.display().to_string();
    // The arguments of a host take its project and its folder of run alone: its other folders of
    // the person come from `HOME`, a folder of the test, never the person's own.
    let home = folder.path().join("home");
    std::fs::create_dir_all(&home)?;
    let host_words = [
        "--project".to_owned(),
        folder.path().join("project").display().to_string(),
        format!(
            "--fact=os.user_runtime_dir={}",
            folder.path().join("run").display()
        ),
    ];
    let host_args = serde_json::json!({ "host_args": host_words }).to_string();
    let (mut read, written) = std::io::pipe()?;
    let mut terminal = Command::new(PROGRAM)
        .args(arguments(
            folder.path(),
            &["launch", &program, "--args", &host_args, "--json"],
        )?)
        .env("HOME", &home)
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("XDG_DATA_HOME")
        .env_remove("XDG_CACHE_HOME")
        .stdin(Stdio::null())
        .stdout(written)
        // The host outlives the tool and writes to its error stream: none kept, so that the end
        // of the tool is the end of what is read.
        .stderr(Stdio::null())
        .spawn()?;
    let mut said = String::new();
    read.read_to_string(&mut said)?;
    let status = terminal.wait()?;
    assert!(status.success(), "{status}: {said}");
    let envelope: Value = serde_json::from_str(&said)?;
    // The end of the job is the answer: the host launched.
    let pid = envelope["result"]["pid"]
        .as_u64()
        .ok_or_else(|| format!("no host: {envelope}"))?;
    let dir = folder
        .path()
        .join("run")
        .join(t3dd_user_folders::ENGINE_USER_FOLDER);
    let reachable = answering_hosts(&dir).map(|hosts| hosts.contains(&pid));
    // The host outlives the tool: stopped here, whatever the test finds.
    let pid = pid.to_string();
    let (stop, words) = if cfg!(windows) {
        ("taskkill", vec!["/F", "/PID", pid.as_str()])
    } else {
        ("kill", vec![pid.as_str()])
    };
    let _stopped = Command::new(stop).args(words).status();
    assert!(reachable?, "the host launched is not announced");
    Ok(())
}

/// `t3dd events follow` attached to a host subscribes to its topics there, so an event that
/// comes between two reads is kept: the host lists its subscription. Fault seen failing: the topics
/// followed without a host alone, the host listing no subscription (#151). The terminal killed, the
/// host gives the subscription back.
#[test]
fn a_following_of_a_host_subscribes_to_its_topics_there() -> Outcome {
    const TOPIC: &str = "job.finished";
    /// Fixed (structure): the one subscription of the following.
    const SUBSCRIPTIONS: u64 = 1;
    let folder = TestFolder::new("cli-host-follow");
    let _host = launch_host(folder.path())?;
    let follow = arguments(folder.path(), &["events", "follow", "--topics", TOPIC])?;
    // Stopped with the test, as a host is.
    let following = Host(
        Command::new(PROGRAM)
            .args(follow)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?,
    );
    let mut lines = opening().to_vec();
    lines.push(call(1, "event.list_topics", &serde_json::json!({})));
    let mut said = None;
    let mut subscribed = |subscriptions: u64| {
        let Ok(output) = bridge(folder.path(), &[], &lines) else {
            return false;
        };
        said = answer(&output, 1);
        said.as_ref()
            .and_then(|said| said["result"]["structuredContent"]["result"]["topics"].as_array())
            .into_iter()
            .flatten()
            .any(|topic| topic["name"] == TOPIC && topic["subscribers"] == subscriptions)
    };
    assert!(seen(&mut || subscribed(SUBSCRIPTIONS)), "subscribed");
    drop(following);
    assert!(seen(&mut || subscribed(0)), "given back: {said:?}");
    Ok(())
}
