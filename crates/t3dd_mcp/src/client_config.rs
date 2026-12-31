//! The configuration a client of MCP takes to start a local server
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2): written once, for the tool and for the editor.

/// Fixed (standard): the configuration of a local server of MCP its clients read: a server of
/// `mcpServers` of the type `stdio`, its command and its arguments (modelcontextprotocol.io,
/// « Connect to local MCP servers »; code.visualstudio.com, « MCP configuration reference »,
/// its portable form; read on 2026-12-14).
const CLIENT_CONFIG: (&str, &str, &str, &str, &str) =
    ("mcpServers", "type", "stdio", "command", "args");

/// The configuration that starts the server of MCP `program` with `arguments`, under the name
/// `server` ([`crate::SERVER_NAME`] when empty), as JSON.
pub fn client_config(server: &str, program: &str, arguments: &[String]) -> String {
    let (servers, kind, stdio, command, given) = CLIENT_CONFIG;
    let name = if server.is_empty() {
        crate::SERVER_NAME
    } else {
        server
    };
    serde_json::json!({
        servers: { name: { kind: stdio, command: program, given: arguments } }
    })
    .to_string()
}
