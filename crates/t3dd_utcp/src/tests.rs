//! The manual of a catalogue written by hand: the template of each tool, the protocols it
//! names, its inputs and outputs, its texts, and the refusals.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use serde_json::{Value, json};
use t3dd_command::{CommandError, SCHEMA_DIALECT, codes};

use crate::manual::{ARGS_FIELD, ARGS_PLACEHOLDER};
use crate::{
    ClientSystem, HttpEndpoint, PROGRAM, STREAMED_COMMAND, TOKEN_VARIABLE, Template, TemplateSet,
    UNIX_INHERITED_VARIABLES, UTCP_VERSION, UtcpEndpoints, WINDOWS_INHERITED_VARIABLES,
    utcp_manual,
};

use t3dd_base::test_support::Outcome;

/// The port of the HTTP server of the tests.
const PORT: u16 = 7411;

/// A command of a catalogue: its name, module and texts.
fn command(name: &str, module: Option<&str>, summary: &str) -> Value {
    json!({
        "name": name,
        "title": name,
        "summary": summary,
        "effect": "observe",
        "undo": "none",
        "module": module,
        "input_schema": {
            "$schema": SCHEMA_DIALECT,
            "type": "object",
            "properties": {"limit": {"type": "integer", "minimum": 0}},
        },
        "result_schema": {"$schema": SCHEMA_DIALECT, "type": "object"},
    })
}

/// The bytes of a full catalogue of `commands`.
fn catalog(commands: &[Value]) -> Vec<u8> {
    json!({
        "format": "t3dd.catalog.v1",
        "api_level": 1,
        "fingerprint": "0",
        "texts": "present",
        "modules": ["demo"],
        "commands": commands,
    })
    .to_string()
    .into_bytes()
}

/// A catalogue of two commands, the one that streams among them.
fn two_commands() -> Vec<u8> {
    catalog(&[
        command(STREAMED_COMMAND, None, "Read the events."),
        command("demo.sum.get", Some("demo"), "Add two numbers."),
    ])
}

/// The HTTP server of the tests.
fn http() -> Result<HttpEndpoint, CommandError> {
    HttpEndpoint::loopback(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), PORT))
}

/// The manual of `bytes` with `endpoints`, read back.
fn manual(bytes: &[u8], endpoints: &UtcpEndpoints) -> Outcome<Value> {
    Ok(serde_json::from_slice(
        utcp_manual(bytes, endpoints)?.as_bytes(),
    )?)
}

/// The manual of the two commands with `endpoints`.
fn manual_of(endpoints: &UtcpEndpoints) -> Outcome<Value> {
    manual(&two_commands(), endpoints)
}

/// The type of the template of each tool, in order.
fn template_types(manual: &Value) -> Vec<&str> {
    manual["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|tool| {
            tool["tool_call_template"]["call_template_type"]
                .as_str()
                .unwrap_or_default()
        })
        .collect()
}

#[test]
fn placeholder_names_the_args_field() {
    assert_eq!(ARGS_PLACEHOLDER, format!("UTCP_ARG_{ARGS_FIELD}_UTCP_END"));
}

#[test]
fn manual_declares_its_versions() -> Outcome {
    let manual = manual_of(&UtcpEndpoints::new(TemplateSet::of(&[Template::Cli])))?;
    assert_eq!(manual["utcp_version"], UTCP_VERSION);
    assert_eq!(manual["manual_version"], "1.0.0");
    assert_eq!(
        manual.as_object().map(serde_json::Map::len),
        Some(3),
        "{manual}"
    );
    Ok(())
}

#[test]
fn same_catalogue_same_bytes() -> Outcome {
    let endpoints = UtcpEndpoints::new(TemplateSet::ALL).with_http(http()?);
    let first = utcp_manual(&two_commands(), &endpoints)?;
    let second = utcp_manual(&two_commands(), &endpoints)?;
    assert_eq!(first, second);
    assert_eq!(first.tool_count(), 2);
    let bytes = first.as_bytes().to_vec();
    assert_eq!(first.into_bytes(), bytes);
    Ok(())
}

#[test]
fn cli_alone_without_http() -> Outcome {
    for templates in [
        TemplateSet::of(&[Template::Cli]),
        TemplateSet::of(&[Template::Cli, Template::Http]),
        TemplateSet::ALL,
    ] {
        let endpoints = UtcpEndpoints::new(templates).with_system(ClientSystem::Unix);
        let written = utcp_manual(&two_commands(), &endpoints)?;
        assert_eq!(written.protocols(), TemplateSet::of(&[Template::Cli]));
        let manual: Value = serde_json::from_slice(written.as_bytes())?;
        assert_eq!(template_types(&manual), ["cli", "cli"]);
        let call = &manual["tools"][1]["tool_call_template"];
        assert_eq!(
            call["commands"][0]["command"],
            format!("{PROGRAM} call demo.sum.get --args UTCP_ARG_args_UTCP_END")
        );
        assert_eq!(
            call["inherit_env_vars"],
            json!(UNIX_INHERITED_VARIABLES),
            "{call}"
        );
        assert_eq!(call["allowed_communication_protocols"], json!(["cli"]));
        assert!(call.get("url").is_none() && call.get("auth").is_none());
    }
    Ok(())
}

#[test]
fn a_windows_client_pipes_the_arguments_in_utf8() -> Outcome {
    let endpoints = UtcpEndpoints::new(TemplateSet::of(&[Template::Cli]))
        .with_system(ClientSystem::Windows)
        .with_program("C:/tools/t3dd.exe")?;
    let manual = manual_of(&endpoints)?;
    let call = &manual["tools"][1]["tool_call_template"];
    assert_eq!(
        call["commands"][0]["command"],
        "& { $OutputEncoding = New-Object System.Text.UTF8Encoding $false; \
         UTCP_ARG_args_UTCP_END | & 'C:/tools/t3dd.exe' call demo.sum.get --args - }"
    );
    assert_eq!(call["inherit_env_vars"], json!(WINDOWS_INHERITED_VARIABLES));
    // A list chosen by the tool replaces the system's.
    let chosen = endpoints.with_inherited_variables(&["PATH", "LOCALAPPDATA"])?;
    let manual = manual_of(&chosen)?;
    assert_eq!(
        manual["tools"][1]["tool_call_template"]["inherit_env_vars"],
        json!(["PATH", "LOCALAPPDATA"])
    );
    Ok(())
}

/// Whether `command` is one PowerShell expression: a block called by `& { … }` that spans the
/// whole command, so that no `;` lies outside it. The reference client captures the output of
/// one statement per line (`$CMD_0_OUTPUT = <command> 2>&1 | Out-String`).
fn one_called_block(command: &str) -> bool {
    let Some(inner) = command
        .strip_prefix("& {")
        .and_then(|rest| rest.strip_suffix('}'))
    else {
        return false;
    };
    // The block that opens first closes last: no brace of the inner text closes it early.
    let mut depth = 0_u32;
    for character in inner.chars() {
        match character {
            '{' => depth += 1,
            '}' if depth == 0 => return false,
            '}' => depth -= 1,
            _ => {}
        }
    }
    depth == 0
}

#[test]
fn the_windows_cli_template_is_one_expression() -> Outcome {
    assert!(one_called_block("& { a; b | & c }"));
    assert!(!one_called_block("a; & { b }"));
    assert!(!one_called_block("& { a }; b"));
    assert!(!one_called_block("& { a } ; & { b }"));
    for program in [PROGRAM, "C:/tools/t3dd.exe", "1.5", "0x10", "007"] {
        let endpoints = UtcpEndpoints::new(TemplateSet::of(&[Template::Cli]))
            .with_system(ClientSystem::Windows)
            .with_program(program)?;
        let manual = manual_of(&endpoints)?;
        let tools = manual["tools"].as_array().map_or(&[][..], Vec::as_slice);
        assert_eq!(tools.len(), 2, "{manual}");
        for tool in tools {
            let command = tool["tool_call_template"]["commands"][0]["command"]
                .as_str()
                .unwrap_or_default();
            assert!(one_called_block(command), "{command}");
            // The program is called by `&` between apostrophes: a name that reads as a number
            // (`0x10`, `007`) stays a name.
            assert!(
                command.contains(&format!("| & '{program}' call ")),
                "{command}"
            );
            // The code page of the console is left as it is.
            assert!(!command.contains("[Console]"), "{command}");
        }
    }
    // Nothing a program may be named closes its apostrophes.
    assert!(
        UtcpEndpoints::new(TemplateSet::of(&[Template::Cli]))
            .with_program("t3dd'; rm")
            .is_err()
    );
    Ok(())
}

#[test]
fn http_when_on_and_asked() -> Outcome {
    let endpoints =
        UtcpEndpoints::new(TemplateSet::of(&[Template::Cli, Template::Http])).with_http(http()?);
    let manual = manual_of(&endpoints)?;
    assert_eq!(template_types(&manual), ["http", "http"]);
    let call = &manual["tools"][1]["tool_call_template"];
    assert_eq!(
        call["url"],
        format!("http://127.0.0.1:{PORT}/v1/commands/demo.sum.get")
    );
    assert_eq!(call["http_method"], "POST");
    assert_eq!(call["body_field"], ARGS_FIELD);
    assert_eq!(
        call["auth"]["api_key"],
        format!("Bearer ${{{TOKEN_VARIABLE}}}")
    );
    assert_eq!(call["auth"]["var_name"], "Authorization");
    assert_eq!(call["auth"]["location"], "header");
    assert_eq!(call["allowed_communication_protocols"], json!(["http"]));
    Ok(())
}

#[test]
fn sse_only_for_the_streamed_command() -> Outcome {
    let endpoints = UtcpEndpoints::new(TemplateSet::ALL).with_http(http()?);
    let written = utcp_manual(&two_commands(), &endpoints)?;
    assert_eq!(
        written.protocols(),
        TemplateSet::of(&[Template::Http, Template::Sse])
    );
    let manual: Value = serde_json::from_slice(written.as_bytes())?;
    assert_eq!(template_types(&manual), ["sse", "http"]);
    let streamed = &manual["tools"][0];
    assert_eq!(
        streamed["tool_call_template"]["url"],
        format!("http://127.0.0.1:{PORT}/v1/commands/{STREAMED_COMMAND}")
    );
    assert!(streamed["tool_call_template"].get("http_method").is_none());
    assert_eq!(
        streamed["tool_call_template"]["headers"],
        json!({"Content-Type": "application/json"})
    );
    assert_eq!(streamed["tool_call_template"]["body_field"], ARGS_FIELD);
    assert!(
        manual["tools"][1]["tool_call_template"]
            .get("headers")
            .is_none()
    );
    assert!(streamed["inputs"]["properties"].get("dry_run").is_none());
    for tool in manual["tools"].as_array().into_iter().flatten() {
        assert_eq!(
            tool["tool_call_template"]["allowed_communication_protocols"],
            json!(["http", "sse"])
        );
    }
    // Without HTTP asked, the stream still has its template, the rest goes by cli.
    let endpoints =
        UtcpEndpoints::new(TemplateSet::of(&[Template::Cli, Template::Sse])).with_http(http()?);
    assert_eq!(template_types(&manual_of(&endpoints)?), ["sse", "cli"]);
    Ok(())
}

#[test]
fn no_template_for_a_command_is_refused() -> Outcome {
    // HTTP off, a template over HTTP asked for: turn HTTP on. The templates asked for do not
    // cover a command, HTTP on or not: ask for another template, never turn HTTP on.
    for (endpoints, hint_command) in [
        (
            UtcpEndpoints::new(TemplateSet::of(&[Template::Http])),
            Some(t3dd_command::grammar::cited_below::HTTP_ENABLE),
        ),
        (
            UtcpEndpoints::new(TemplateSet::of(&[Template::Sse, Template::Http])),
            Some(t3dd_command::grammar::cited_below::HTTP_ENABLE),
        ),
        (UtcpEndpoints::new(TemplateSet::of(&[Template::Sse])), None),
        (
            UtcpEndpoints::new(TemplateSet::of(&[Template::Sse])).with_http(http()?),
            None,
        ),
        (
            UtcpEndpoints::new(TemplateSet::NONE).with_http(http()?),
            None,
        ),
        (UtcpEndpoints::new(TemplateSet::NONE), None),
    ] {
        let error = utcp_manual(&two_commands(), &endpoints).err();
        assert_eq!(
            error.as_ref().map(CommandError::code),
            Some(codes::UNAVAILABLE),
            "{endpoints:?}"
        );
        let template = error.map(|error| error.0.message.template());
        assert_eq!(
            template.map(|template| template.hint_command),
            Some(hint_command),
            "{endpoints:?}"
        );
        if hint_command.is_none() {
            assert!(
                template
                    .and_then(|template| template.hint)
                    .is_some_and(|hint| hint.contains("utcp.templates")),
                "{endpoints:?}"
            );
        }
    }
    // An empty catalogue needs no template.
    let empty = utcp_manual(&catalog(&[]), &UtcpEndpoints::new(TemplateSet::NONE))?;
    assert_eq!(
        (empty.tool_count(), empty.protocols()),
        (0, TemplateSet::NONE)
    );
    Ok(())
}

#[test]
fn inputs_wrap_the_arguments_by_template() -> Outcome {
    let schema =
        json!({"type": "object", "properties": {"limit": {"type": "integer", "minimum": 0}}});
    let cli = manual_of(&UtcpEndpoints::new(TemplateSet::of(&[Template::Cli])))?;
    let inputs = &cli["tools"][1]["inputs"];
    assert_eq!(inputs["$schema"], SCHEMA_DIALECT);
    assert_eq!(inputs["required"], json!([ARGS_FIELD]));
    assert_eq!(inputs["additionalProperties"], false);
    assert_eq!(inputs["properties"]["args"]["type"], "string");
    assert_eq!(
        inputs["properties"]["args"]["contentMediaType"],
        "application/json"
    );
    assert_eq!(inputs["properties"]["args"]["contentSchema"], schema);
    // No field `dry_run` under `cli`: the manual says to go through `command.call`.
    assert!(inputs["properties"].get("dry_run").is_none());
    assert!(
        inputs["properties"]["args"]["description"]
            .as_str()
            .is_some_and(
                |text| text.contains(t3dd_command::CALL_BY_NAME) && text.contains("dry_run")
            ),
        "{inputs}"
    );
    // Written as sentences: no run of spaces left by a line cut in the source.
    assert!(
        inputs["properties"]["args"]["description"]
            .as_str()
            .is_some_and(|text| !text.contains("  ")),
        "{inputs}"
    );
    let http =
        manual_of(&UtcpEndpoints::new(TemplateSet::of(&[Template::Http])).with_http(http()?))?;
    let inputs = &http["tools"][1]["inputs"];
    assert_eq!(inputs["properties"]["args"], schema);
    assert_eq!(
        inputs["properties"]["dry_run"]["enum"],
        json!(["true", "false"])
    );
    Ok(())
}

#[test]
fn outputs_are_the_envelope_of_the_result() -> Outcome {
    let manual = manual_of(&UtcpEndpoints::new(TemplateSet::of(&[Template::Cli])))?;
    let outputs = &manual["tools"][1]["outputs"];
    assert_eq!(
        *outputs,
        t3dd_command::envelope_schema(json!({"type": "object"}))
    );
    Ok(())
}

#[test]
fn description_and_tags_follow_the_catalogue() -> Outcome {
    let mut detailed = command("demo.sum.get", Some("demo"), "Add two numbers.");
    detailed["details"] = Value::from("Answers their sum.");
    let mut textless = command("frame.status", Some("frame"), "");
    textless.as_object_mut().map(|map| map.remove("summary"));
    let bytes = catalog(&[detailed, textless]);
    let manual = manual(
        &bytes,
        &UtcpEndpoints::new(TemplateSet::of(&[Template::Cli])),
    )?;
    assert_eq!(
        manual["tools"][0]["description"],
        "Add two numbers.\n\nAnswers their sum.\n\nEffect: observe; undo: none."
    );
    assert_eq!(manual["tools"][0]["tags"], json!(["demo", "observe"]));
    assert_eq!(
        manual["tools"][1]["description"],
        "Effect: observe; undo: none."
    );
    assert_eq!(manual["tools"][1]["tags"], json!(["frame", "observe"]));
    let foundation = manual_of(&UtcpEndpoints::new(TemplateSet::of(&[Template::Cli])))?;
    assert_eq!(
        foundation["tools"][0]["tags"],
        json!(["event", "observe", "core"])
    );
    // A domain named as its class of effect: each tag once.
    let mut resume = command("persist.pending.resume", None, "Resume a write.");
    resume["effect"] = Value::from("persist");
    let persisted = self::manual(
        &catalog(&[resume]),
        &UtcpEndpoints::new(TemplateSet::of(&[Template::Cli])),
    )?;
    assert_eq!(persisted["tools"][0]["tags"], json!(["persist", "core"]));
    Ok(())
}

#[test]
fn a_deprecated_command_says_what_replaces_it() -> Outcome {
    let mut old = command("demo.total.get", Some("demo"), "Add two numbers.");
    old["deprecated"] = json!({"replaced_by": "demo.sum.get", "until": "P3"});
    let full = catalog(&[old]);
    let manual = manual(
        &full,
        &UtcpEndpoints::new(TemplateSet::of(&[Template::Cli])),
    )?;
    let replaced = "Deprecated: call demo.sum.get instead; this name goes at the end of P3.";
    assert_eq!(
        manual["tools"][0]["description"],
        format!("Add two numbers.\n\n{replaced}\n\nEffect: observe; undo: none.")
    );
    // OpenAPI says the same, its summary given once in its own field, and marks the operation.
    let openapi: Value = serde_json::from_slice(&t3dd_command::catalog_to_openapi(&full)?)?;
    let operation = &openapi["paths"]["/v1/commands/demo.total.get"]["post"];
    assert_eq!(operation["summary"], "Add two numbers.");
    assert_eq!(operation["description"], replaced);
    assert_eq!(operation["deprecated"], true);
    Ok(())
}

#[test]
fn the_program_of_the_cli_template_is_the_one_given() -> Outcome {
    let endpoints = UtcpEndpoints::new(TemplateSet::of(&[Template::Cli]))
        .with_system(ClientSystem::Unix)
        .with_program("target/debug/t3dd")?;
    let manual = manual_of(&endpoints)?;
    assert_eq!(
        manual["tools"][1]["tool_call_template"]["commands"][0]["command"],
        "target/debug/t3dd call demo.sum.get --args UTCP_ARG_args_UTCP_END"
    );
    Ok(())
}

#[test]
fn what_is_not_a_catalogue_is_refused() {
    let cli = UtcpEndpoints::new(TemplateSet::of(&[Template::Cli]));
    let mut off_grammar = command("demo.sum.get", None, "x");
    off_grammar["name"] = Value::from("demo.sum.get;rm");
    let mut no_schema = command("demo.sum.get", None, "x");
    no_schema
        .as_object_mut()
        .map(|map| map.remove("result_schema"));
    let mut no_effect = command("demo.sum.get", None, "x");
    no_effect.as_object_mut().map(|map| map.remove("effect"));
    let not_full = json!({"format": "t3dd.catalog.v1", "api_level": 1})
        .to_string()
        .into_bytes();
    let other_format = json!({"format": "other", "api_level": 1, "commands": []})
        .to_string()
        .into_bytes();
    let no_level = json!({"format": "t3dd.catalog.v1", "commands": []})
        .to_string()
        .into_bytes();
    for bytes in [
        b"not json".to_vec(),
        not_full,
        other_format,
        no_level,
        catalog(&[off_grammar]),
        catalog(&[no_schema]),
        catalog(&[no_effect]),
    ] {
        assert_eq!(
            utcp_manual(&bytes, &cli).err().map(|error| error.code()),
            Some(codes::INVALID_ARGUMENTS),
            "{}",
            String::from_utf8_lossy(&bytes)
        );
    }
}
