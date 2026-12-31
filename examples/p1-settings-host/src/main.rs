//! A host without a window that serves its settings over MCP:
//! the facade starts the host, of the kind `tool` and
//! the profile `headless`, and its service loop serves the registry; the server of MCP of
//! `t3dd_mcp` reads its requests on the standard input and writes its answers on the standard
//! output, which nothing else writes. What the program says otherwise goes to the standard
//! error. The input ends: the server ends, the host stops in order and the program returns.

#![deny(clippy::print_stdout)]

use std::io::{self, BufReader};
use std::process::ExitCode;
use std::sync::Arc;

use t3dd_base::{HostKind, HostProfile};
use t3dd_engine::{HostLaunch, ProgramCommands, ServedBy, ServerCounters, error_text, start};
use t3dd_mcp::{GateHost, McpServer, McpSettings, ServeThreads, serve_lines_on};
use t3dd_reflect::value_as;
use t3dd_settings::SettingSetDecl;

/// The sets the program passes to the facade, which does not link `t3dd_mcp`.
static PASSED_SETS: &[&SettingSetDecl] = &[McpSettings::DECL];

/// The threads of the server: dedicated threads of the scheduler, of the role `Service`.
struct HostThreads<'a>(&'a ServedBy);

impl ServeThreads for HostThreads<'_> {
    fn spawn(&self, name: &'static str, body: Box<dyn FnOnce() + Send>) -> io::Result<()> {
        // The code and the text of a refusal kept in the message of the error.
        self.0
            .spawn_dedicated(name, body)
            .map_err(|error| io::Error::other(error_text(&error)))
    }
}

/// The counters of the gate, read by `engine.host.status`.
struct GateCounters(GateHost);

impl ServerCounters for GateCounters {
    fn unclaimed_envelopes(&self) -> u64 {
        self.0.unclaimed_envelopes()
    }
    fn router_rounds(&self) -> u64 {
        self.0.router_rounds()
    }
    fn router_sleeps(&self) -> u64 {
        self.0.router_sleeps()
    }
    fn calls_waiting_for_a_place(&self) -> u64 {
        u64::try_from(self.0.calls_waiting_for_a_place()).unwrap_or(u64::MAX)
    }
}

/// Serves MCP on the standard input and output until the input ends.
fn serve(served: ServedBy) -> io::Result<()> {
    let settings = served
        .resolved(McpSettings::DECL)
        .and_then(value_as::<McpSettings>)
        .cloned()
        .unwrap_or_default();
    let threads = HostThreads(&served);
    let gate = GateHost::new(
        served.commands(),
        served.agent_source(settings.grants()),
        &settings,
        &threads,
    )?;
    // Held here while the server serves: the host reads them through a weak reference.
    let counters: Arc<dyn ServerCounters> = Arc::new(GateCounters(gate.clone()));
    let _counted = served.count_server(&counters);
    let mut server = McpServer::new(Box::new(gate.clone()), settings);
    // A new copy of `mcp.*` the registry publishes reaches the server at its next request.
    let inbox = server.settings_inbox();
    let _followed = served.follow(
        McpSettings::DECL,
        Box::new(move |values| {
            if let Some(settings) = value_as::<McpSettings>(values) {
                inbox.post(settings);
            }
        }),
    );
    let input = Box::new(BufReader::new(io::stdin()));
    let mut output = io::stdout().lock();
    let outcome = serve_lines_on(&mut server, input, &mut output, &threads);
    // The input ended: the calls still waiting hear the end, the router ends.
    gate.close();
    outcome
}

fn main() -> ExitCode {
    let launch = HostLaunch {
        kind: HostKind::Tool,
        profile: HostProfile::Headless,
        arguments: std::env::args().skip(1).collect(),
        sets: PASSED_SETS,
        program: ProgramCommands::NONE,
    };
    match start(launch) {
        Ok(host) => host.serve_without_track(Box::new(serve)),
        Err(refused) => {
            eprintln!("{}", error_text(&refused));
            ExitCode::FAILURE
        }
    }
}
