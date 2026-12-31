# p1-settings-host

A host without a window that serves the settings of the engine over MCP, on its standard input
and output. It starts the engine's foundation, the scheduler and the registry of settings, reads
the files of a project, then answers the requests of an MCP client, one JSON-RPC message per
line, until its input ends.

```sh
cargo run -p p1-settings-host -- --project path/to/project
```

Writes wait for a person to confirm them unless the launch grants their class:

```sh
cargo run -p p1-settings-host -- --project path/to/project --grant control
```

Its standard output holds only MCP messages; everything else it says (a file it could not read,
a refused start) goes to the standard error. The full page, with an example exchange, the
arguments and what each step costs: `docs/help/en/commands-and-automation/settings-host.md`.

Its tests launch it as a subprocess, as a client does:

```sh
cargo test -p p1-settings-host
```
