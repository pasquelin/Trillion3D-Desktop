//! The program `t3dd` from end to end (docs/design/commandes.md §3.12, §12): launched as a person
//! would, its folders of the user and its private folder those of the test; its answer read as
//! JSON, its exit status as §3.12.1 says it.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::Value;
use t3dd_base::test_support::{Outcome, TestFolder};
use t3dd_cli::{
    FOLLOW, PROCESS_ENTRY_POINTS, SHORTCUTS, STATUS_DONE, STATUS_LINK, cli_tree, leak_catalog,
};
use t3dd_engine::test_support::launch_arguments;

/// The program built for the tests.
const PROGRAM: &str = env!("CARGO_BIN_EXE_t3dd");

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

/// One request of HTTP/1.1 to `address`, its status line and its body.
fn request(address: &str, head: &str, body: &str) -> std::io::Result<(String, String)> {
    use std::io::Read;
    let mut stream = std::net::TcpStream::connect(address)?;
    let written = format!(
        "{head}\r\nHost: {address}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(written.as_bytes())?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    let status = answer.lines().next().unwrap_or_default().to_owned();
    let body = answer
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_owned())
        .unwrap_or_default();
    Ok((status, body))
}

/// `t3dd serve --http` serves a command over HTTP to whom gives its token, and no one else.
#[test]
fn the_server_of_http_serves_a_command_to_its_token_only() -> Outcome {
    let folder = TestFolder::new("cli-terminal-http");
    let mut server = launched(folder.path(), &["serve", "--http"])?;
    let dir = folder.path().join("run").join("t3dd");
    let name = format!("t{}", server.id());
    let announcement = dir.join(format!("{name}.http.json"));
    let mut read = None;
    let _seen = t3dd_base::test_support::until_within(
        t3dd_base::test_support::TEST_WAIT_LIMIT,
        std::time::Duration::from_millis(10),
        &mut || {
            read = std::fs::read(&announcement).ok();
            read.is_some()
        },
    );
    let served = (|| -> Outcome {
        let read = read.ok_or("the server never announced itself")?;
        let announced: Value = serde_json::from_slice(&read)?;
        let address = announced["address"]
            .as_str()
            .ok_or("no address")?
            .to_owned();
        let token = std::fs::read_to_string(dir.join(format!("{name}.http.token")))?;
        let (status, _) = request(&address, "POST /v1/commands/http.status HTTP/1.1", "{}")?;
        assert!(status.contains("401"), "{status}");
        let (status, body) = request(
            &address,
            &format!("POST /v1/commands/http.status HTTP/1.1\r\nAuthorization: Bearer {token}"),
            "{}",
        )?;
        assert!(status.contains("200"), "{status}");
        let envelope: Value = serde_json::from_str(&body)?;
        assert_eq!(envelope["result"]["on"], true, "{envelope}");
        let (status, _) = request(
            &address,
            &format!(
                "POST /v1/commands/http.status HTTP/1.1\r\nAuthorization: Bearer {token}\r\nOrigin: http://a.page"
            ),
            "{}",
        )?;
        assert!(status.contains("403"), "{status}");
        Ok(())
    })();
    server.kill()?;
    server.wait()?;
    served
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
    assert_eq!(status(&output), Some(STATUS_DONE), "{output:?}");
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
    assert_eq!(status(&output), Some(STATUS_LINK), "{output:?}");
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
    assert_eq!(status(&output), Some(STATUS_DONE), "{output:?}");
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

/// Every command of the catalogue of the tool is a subcommand of the terminal, under its domain
/// or by `call`; every subcommand of the terminal is a command of the catalogue, `call`, a
/// shortcut to a command of the catalogue, or an entry point of the process (§3.12.1).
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
    assert_eq!(status(&output), Some(STATUS_DONE), "{output:?}");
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
        let mut node = &tree;
        for word in name.split('.') {
            node = node
                .find_subcommand(word)
                .ok_or_else(|| format!("{name} is not a subcommand of the terminal"))?;
        }
    }
    for sub in tree.get_subcommands() {
        let word = sub.get_name();
        let known = word == "call"
            || (word == FOLLOW.0 && names.contains(&FOLLOW.2))
            || word == "help"
            || SHORTCUTS
                .iter()
                .any(|shortcut| shortcut.words == word && names.contains(&shortcut.command))
            || PROCESS_ENTRY_POINTS.iter().any(|entry| entry.words == word)
            || names
                .iter()
                .any(|name| name.split('.').next() == Some(word));
        assert!(
            known,
            "the subcommand {word} is no command of the catalogue"
        );
    }
    Ok(())
}

/// Fixed (structure): the seed of the third composition of modules (C-8), written in the test.
const COMPOSITION_SEED: u64 = 0x7d3d_0006;

/// C-8 on three compositions of modules (every module, the foundation alone, a part drawn by a
/// seed): every command of the catalogue is a subcommand of the terminal, and no domain of a
/// module absent is one.
#[test]
#[ignore = "run by the command-parity step"]
fn parity_terminal() -> Outcome {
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
        for absent in every().iter().filter(|module| !present.contains(module)) {
            assert!(
                tree.find_subcommand(absent).is_none(),
                "the domain of the absent module {absent} is a subcommand"
            );
        }
    }
    Ok(())
}
