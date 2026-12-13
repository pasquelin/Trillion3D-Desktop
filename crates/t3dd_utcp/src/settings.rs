//! The settings `utcp.*` (docs/design/commandes.md §9.4, amendment 32 points 14 and 21): declared
//! here, by the derivation of `t3dd_settings`, each default written once, in the attributes of
//! its field. The tool `t3dd` inscribes the set and makes the [`UtcpEndpoints`] of a manual from
//! its values ([`UtcpSettings::endpoints`]): the templates a manual writes, the program its `cli`
//! template runs, and the variables of the environment that template passes on.

use t3dd_command::CommandError;
use t3dd_command::settings::PATH_SETTING_MAX_BYTES;
use t3dd_reflect::Reflect;
use t3dd_settings::{SettingList, Settings};

use crate::endpoints::{ClientSystem, HttpEndpoint, PROGRAM, Template, TemplateSet, UtcpEndpoints};

/// Setting bound (utcp.cli.program): the cell of a path of `t3dd_command`, in the width of a
/// length.
pub const PROGRAM_BYTES_MOST: u32 = {
    assert!(PATH_SETTING_MAX_BYTES <= u32::MAX as usize);
    PATH_SETTING_MAX_BYTES as u32
};

/// Setting bound (utcp.templates): each template at most once.
pub const TEMPLATES_MOST: u32 = {
    assert!(Template::ALL.len() <= u32::MAX as usize);
    Template::ALL.len() as u32
};

/// The default of `utcp.templates`: `cli`, which runs without a server, and `http`, written
/// only while the HTTP server of the tool is on (the manual falls back to `cli` otherwise).
fn default_templates() -> SettingList<Template> {
    SettingList::of(&[Template::Cli, Template::Http])
}

/// The default of `utcp.cli.inherited_variables`: the variables the reference client passes on
/// for the system of this build, completed by every variable the engine reads to find the
/// folders of the person ([`ClientSystem::inherited_variables`]).
fn default_inherited_variables() -> SettingList<String> {
    let names: Vec<String> = ClientSystem::of_this_build()
        .inherited_variables()
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    SettingList::of(&names)
}

/// The settings `utcp.*`: what a manual of UTCP offers its client.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "utcp.settings", version = 1, default)]
#[settings(domain = "utcp", group = none)]
pub struct UtcpSettings {
    /// The templates a manual writes: `cli` always works, `http` and `sse` while the HTTP server
    /// of the tool is on.
    #[setting(default = default_templates(), machine = none,
              origin = "standard: utcp 1.2.0, plain HTTP only towards a literal local loopback; reasoning: cli works without a server",
              sources = "user", writer = author,
              takes_effect = reload(host, reason = "the manual is written for the templates the tool offers when it starts"))]
    #[reflect(length(0..=TEMPLATES_MOST))]
    templates: SettingList<Template>,

    /// The program the `cli` template runs, found on the `PATH` of the client.
    #[setting(default = PROGRAM.to_owned(), machine = none,
              origin = "reasoning: the tool t3dd, as it is installed",
              sources = "user", writer = author,
              takes_effect = next_boundary)]
    #[reflect(length(1..=PROGRAM_BYTES_MOST))]
    cli_program: String,

    /// The variables of the environment the `cli` template passes on: they replace the list of
    /// the client, which must then be complete.
    #[setting(default = default_inherited_variables(), machine = none,
              origin = "standard: the default inherited variables of the reference client of UTCP, and the variables the engine reads to find the folders of the person",
              sources = "user", writer = author,
              takes_effect = next_boundary)]
    #[reflect(length(0..=256))]
    cli_inherited_variables: SettingList<String>,
}

impl UtcpSettings {
    /// The templates asked for.
    pub fn templates(&self) -> TemplateSet {
        self.templates
            .iter()
            .fold(TemplateSet::NONE, |set, template| set.with(template))
    }

    /// The program of the `cli` template.
    pub fn cli_program(&self) -> &str {
        &self.cli_program
    }

    /// What a manual offers under these settings — the templates `templates` asked by a call,
    /// those of `utcp.templates` when it asks none —, with the HTTP server of the tool at `http`
    /// when it is on: refused when the program or a variable is not one the shell of a client
    /// reads as itself.
    pub fn endpoints(
        &self,
        templates: Option<TemplateSet>,
        http: Option<HttpEndpoint>,
    ) -> Result<UtcpEndpoints, CommandError> {
        let variables = self.cli_inherited_variables.texts();
        let endpoints = UtcpEndpoints::new(templates.unwrap_or_else(|| self.templates()))
            .with_program(&self.cli_program)?
            .with_inherited_variables(&variables)?;
        Ok(match http {
            Some(http) => endpoints.with_http(http),
            None => endpoints,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, SocketAddr};

    use super::*;

    /// The defaults give the manual of today: `cli` and `http`, the program `t3dd`, the
    /// variables of this system.
    #[test]
    fn the_defaults_give_the_endpoints_of_this_system() -> Result<(), CommandError> {
        let settings = UtcpSettings::default();
        let endpoints = settings.endpoints(None, None)?;
        assert_eq!(
            endpoints.templates(),
            TemplateSet::NONE.with(Template::Cli).with(Template::Http)
        );
        assert_eq!(endpoints.program(), PROGRAM);
        let expected: Vec<&str> = ClientSystem::of_this_build().inherited_variables().to_vec();
        let inherited: Vec<&str> = endpoints
            .inherited_variables()
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(inherited, expected);
        assert_eq!(endpoints.http(), None);
        Ok(())
    }

    /// The HTTP server, when it is on, reaches the endpoints.
    #[test]
    fn the_http_server_reaches_the_endpoints() -> Result<(), CommandError> {
        let at = HttpEndpoint::loopback(SocketAddr::from((Ipv4Addr::LOCALHOST, 7400)))?;
        let endpoints = UtcpSettings::default()
            .endpoints(Some(TemplateSet::NONE.with(Template::Cli)), Some(at))?;
        assert_eq!(endpoints.templates(), TemplateSet::NONE.with(Template::Cli));
        assert_eq!(endpoints.http(), Some(at));
        Ok(())
    }

    /// A program the shell of a client would split is refused, as the endpoints refuse it.
    #[test]
    fn a_program_of_two_words_is_refused() {
        let settings = UtcpSettings {
            cli_program: "t3dd --x".to_owned(),
            ..UtcpSettings::default()
        };
        assert_eq!(
            settings
                .endpoints(None, None)
                .err()
                .map(|error| error.code()),
            Some(t3dd_command::codes::INVALID_ARGUMENTS)
        );
    }
}
