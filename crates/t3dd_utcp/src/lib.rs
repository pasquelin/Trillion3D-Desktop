//! UTCP manual generated from the command registry.
//!
//! Work package P1, lot `commandes-L5`. Design: `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` (§3.12.3, §9.1,
//! §9.4, §12, §14).
//!
//! A client of UTCP calls the commands of the engine directly, without a server of ours in
//! between, by the manual this crate writes: one tool per command of the catalogue, named as
//! the command, with the schema of its arguments and the envelope `t3dd.result.v1` of its
//! result, and a template that says how to call it — `cli` (`t3dd call <name> --args
//! <json>`, always; for a Windows client, the arguments through the standard input), `http`
//! (`POST /v1/commands/<name>` on `127.0.0.1`, when the HTTP server of the tool is on), `sse`
//! (the same route, read as a stream, for `event.read`).
//!
//! - [`utcp_manual`]: the manual of a catalogue, a pure function of its bytes and of the
//!   [`UtcpEndpoints`]; the tool `t3dd` answers `utcp.get_manual`, writes `utcp.export_manual`
//!   and serves `GET /utcp` with it.
//! - [`UtcpEndpoints`], [`HttpEndpoint`], [`TemplateSet`], [`Template`], [`ClientSystem`]: what
//!   the manual offers and for which client, each value checked when it is made.
//! - [`UtcpSettings`]: the settings `utcp.*` (`utcp.templates`, `utcp.cli.program`,
//!   `utcp.cli.inherited_variables`), declared here; the tool `t3dd` inscribes the set and makes
//!   the endpoints of a manual from its values.
//! - [`refusal_of`]: an error of a command made from a template, its marks filled in one pass;
//!   the tool `t3dd` makes its refusals with it.
//!
//! No crate of UTCP (DEC-061). The specification publishes no schema of its manual: ours,
//! written from the pages of version 1.1, is `schema/manual-1.1.schema.json`, against which
//! the tests validate every manual.
//!
//! ```
//! use t3dd_utcp::{ClientSystem, Template, TemplateSet, UtcpEndpoints, utcp_manual};
//!
//! let catalog = br#"{"format": "t3dd.catalog.v1", "api_level": 1, "commands": [{
//!     "name": "session.info", "summary": "Describe the session.", "effect": "observe",
//!     "undo": "none", "module": null,
//!     "input_schema": {"type": "object", "properties": {}},
//!     "result_schema": {"type": "object", "properties": {}}}]}"#;
//! let endpoints =
//!     UtcpEndpoints::new(TemplateSet::NONE.with(Template::Cli)).with_system(ClientSystem::Unix);
//! let manual = utcp_manual(catalog, &endpoints)?;
//! let text = String::from_utf8_lossy(manual.as_bytes());
//! assert!(text.contains(r#""command":"t3dd call session.info --args UTCP_ARG_args_UTCP_END""#));
//! # Ok::<(), t3dd_command::CommandError>(())
//! ```

mod endpoints;
mod manual;
mod refusal;
mod settings;

pub use endpoints::{
    ClientSystem, HttpEndpoint, PROGRAM, Template, TemplateSet, UNIX_FOLDER_VARIABLES,
    UNIX_INHERITED_VARIABLES, UtcpEndpoints, WINDOWS_FOLDER_VARIABLES, WINDOWS_INHERITED_VARIABLES,
};
pub use manual::{STREAMED_COMMAND, TOKEN_VARIABLE, UTCP_VERSION, UtcpManual, utcp_manual};
pub use refusal::refusal_of;
pub use settings::{INHERITED_VARIABLES_MOST, PROGRAM_BYTES_MOST, TEMPLATES_MOST, UtcpSettings};

#[cfg(test)]
mod tests;
