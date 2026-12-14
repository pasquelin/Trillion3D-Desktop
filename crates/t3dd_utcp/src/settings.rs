//! The settings `utcp.*` (docs/design/commandes.md §9.4, amendment 32 points 14 and 21): declared
//! here, by the derivation of `t3dd_settings`, each default written once, in the attributes of
//! its field. The tool `t3dd` inscribes the set and makes the [`UtcpEndpoints`] of a manual from
//! its values ([`UtcpSettings::endpoints`]): the templates a manual writes, the program its `cli`
//! template runs, and the variables of the environment that template passes on.

use t3dd_command::CommandError;
use t3dd_command::settings::PATH_SETTING_MAX_BYTES;
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{CombinationError, SettingList, SettingSetValue, Settings};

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

/// Setting bound (utcp.cli.inherited_variables): the variables of an environment a client passes
/// on, past the lists of the reference client and of the folders of the person on every system.
pub const INHERITED_VARIABLES_MOST: u32 = 256;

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

/// Fixed (format): the setting of the program of the `cli` template, as a refusal names it.
static PROGRAM_SETTING: &[&str] = &["utcp.cli.program"];
/// Fixed (format): the setting of the variables of the `cli` template, as a refusal names it.
static VARIABLES_SETTING: &[&str] = &["utcp.cli.inherited_variables"];
/// Fixed (format): the setting of the templates, as a refusal names it.
static TEMPLATES_SETTING: &[&str] = &["utcp.templates"];

/// The check of the set, at each write: the program of the `cli` template is one word the shell
/// of a client reads as itself, each variable a name, each template asked once — what a manual
/// would refuse later is refused when it is set.
fn written_as_a_manual_takes_them(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let Some(settings) = value_as::<UtcpSettings>(set) else {
        return Ok(());
    };
    let endpoints = UtcpEndpoints::new(TemplateSet::NONE);
    if endpoints
        .clone()
        .with_program(&settings.cli_program)
        .is_err()
    {
        return Err(CombinationError {
            settings: PROGRAM_SETTING,
            reason: "the program of the cli template is one word, without a space, a quote or a sign the shell of a client reads",
        });
    }
    if endpoints
        .with_inherited_variables(&settings.cli_inherited_variables.texts())
        .is_err()
    {
        return Err(CombinationError {
            settings: VARIABLES_SETTING,
            reason: "each variable passed on by the cli template is the name of a variable of the environment",
        });
    }
    let mut seen = TemplateSet::NONE;
    for template in settings.templates.iter() {
        if seen.contains(template) {
            return Err(CombinationError {
                settings: TEMPLATES_SETTING,
                reason: "each template is asked once",
            });
        }
        seen = seen.with(template);
    }
    Ok(())
}

/// The settings `utcp.*`: what a manual of UTCP offers its client.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "utcp.settings", version = 1, default)]
#[settings(domain = "utcp", group = none, check = written_as_a_manual_takes_them)]
pub struct UtcpSettings {
    /// The templates a manual writes: `cli` always works, `http` and `sse` while the HTTP server
    /// of the tool is on.
    #[setting(default = default_templates(), machine = none,
              origin = "standard: utcp 1.2.0, plain HTTP only towards a literal local loopback; reasoning: cli works without a server",
              sources = "user", writer = author,
              takes_effect = next_boundary)]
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
    #[reflect(length(0..=INHERITED_VARIABLES_MOST))]
    cli_inherited_variables: SettingList<String>,
}

impl UtcpSettings {
    /// The templates asked for.
    pub fn templates(&self) -> TemplateSet {
        self.templates
            .iter()
            .fold(TemplateSet::NONE, |set, template| set.with(template))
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

    /// A program the shell of a client would split, a variable that is no name and a template
    /// asked twice are refused when they are set, not when a manual is written (B9).
    #[test]
    fn a_value_a_manual_would_refuse_is_refused_when_it_is_set() {
        let program = UtcpSettings {
            cli_program: "t3dd --x".to_owned(),
            ..UtcpSettings::default()
        };
        assert!(written_as_a_manual_takes_them(&program).is_err());
        let variable = UtcpSettings {
            cli_inherited_variables: SettingList::of(&["A B".to_owned()]),
            ..UtcpSettings::default()
        };
        assert!(written_as_a_manual_takes_them(&variable).is_err());
        let twice = UtcpSettings {
            templates: SettingList::of(&[Template::Cli, Template::Cli]),
            ..UtcpSettings::default()
        };
        assert!(written_as_a_manual_takes_them(&twice).is_err());
        assert!(written_as_a_manual_takes_them(&UtcpSettings::default()).is_ok());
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
