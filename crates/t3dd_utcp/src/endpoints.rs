//! How a client reaches the commands of a manual (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.3): the
//! templates asked for (`cli`, `http`, `sse`), the address of the HTTP server of the tool when
//! it is on, and the program the `cli` template runs. Each value is checked once, when it is
//! made, so that a manual is never written with an address other than `127.0.0.1` or a program the
//! shell of a client would read as more than one word.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use t3dd_base::MessageTemplate;
use t3dd_command::{CommandError, codes};
use t3dd_reflect::Reflect;
use t3dd_settings::SettingChoice;

use crate::refusal::refusal;

/// The program the `cli` template runs: the tool, found on the `PATH` of the client; the default
/// of `utcp.cli.program`, read by its declaration and by [`UtcpEndpoints::new`].
pub const PROGRAM: &str = t3dd_command::grammar::TOOL_NAME;

/// A way of calling a command that a manual can write; a choice of `utcp.templates`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, SettingChoice, Reflect)]
#[reflect(name = "utcp.template")]
pub enum Template {
    /// `t3dd call <name> --args <json>`: runs without a server.
    Cli,
    /// `POST /v1/commands/<name>` on the HTTP server of the tool, when it is on.
    Http,
    /// The same route read as a stream of server-sent events, for the command that streams.
    Sse,
}

impl Template {
    /// Fixed (structure): every template, `cli`, `http` and `sse`, in the order a manual lists
    /// its protocols.
    pub const ALL: [Self; 3] = [Self::Cli, Self::Http, Self::Sse];

    /// The protocol type of the template, as UTCP names it (`call_template_type`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cli => "cli",
            Self::Http => "http",
            Self::Sse => "sse",
        }
    }

    /// The template of a protocol type, as the argument `templates` and the setting
    /// `utcp.templates` name it.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|template| template.as_str() == name)
    }
}

t3dd_base::define_flags! {
    /// A set of templates: those asked for, or those a manual uses.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct TemplateSet(u8) of Template;
}

/// The HTTP server of the tool: a port of `127.0.0.1`, written literally in each template,
/// as the OpenAPI form of the catalogue names it, and plain HTTP that the reference client
/// accepts (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.1, §3.12.3: HTTP is local in P1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HttpEndpoint {
    address: SocketAddr,
}

/// The refusal of an address other than `127.0.0.1`, or of no port.
static NOT_LOOPBACK: MessageTemplate = MessageTemplate::checked(
    "the HTTP server of the tool is not on a port of 127.0.0.1: {address}",
    &["address"],
    Some("the tool serves HTTP on 127.0.0.1 only; read its address from http.status"),
    Some(t3dd_command::grammar::cited_below::HTTP_STATUS),
);

/// The refusal of a program the shell of a client would not read as one word.
static PROGRAM_NOT_A_WORD: MessageTemplate = MessageTemplate::checked(
    "the program of the cli template is not one plain word: {program}",
    &["program"],
    Some(
        "name the tool by letters, digits, '_', '.', '/' and '-' only, not starting with '-'; \
         a Windows path starts with its drive written X:/",
    ),
    None,
);

/// The refusal of a name of variable the client could not pass on.
static VARIABLE_NOT_A_NAME: MessageTemplate = MessageTemplate::checked(
    "not a name of environment variable: {variable}",
    &["variable"],
    Some("name a variable by letters, digits, '_' and parentheses only"),
    None,
);

/// The variables of the environment the engine reads to find the folders of the person, under
/// Unix (`UNIX_FOLDER_VARIABLES`) and under Windows (`WINDOWS_FOLDER_VARIABLES`), published by the
/// crate that reads them (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the configuration, the data, the cache
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.6, `os.user_*_dir`), and the private folder where the tool finds its hosts
/// (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.1). The `cli` template passes on each: without them, `t3dd call` run by
/// a client of UTCP would read other folders than the terminal does.
pub use t3dd_user_folders::{UNIX_FOLDER_VARIABLES, WINDOWS_FOLDER_VARIABLES};

/// The variables of the environment the reference client of UTCP passes to a `cli` command
/// under Unix when the template names none (`python-utcp`,
/// `cli_communication_protocol.py`, `_DEFAULT_INHERITED_KEYS_UNIX`, read on 2026-11-24), and
/// every variable the engine reads to find the folders of the user (`UNIX_FOLDER_VARIABLES`:
/// `TMPDIR`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`, `XDG_RUNTIME_DIR`, `HOME`
/// already there). A list given replaces the client's: it is complete.
pub const UNIX_INHERITED_VARIABLES: &[&str] = &[
    "PATH",
    "HOME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "USER",
    "LOGNAME",
    "SHELL",
    "TZ",
    "TERM",
    "TMPDIR",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_RUNTIME_DIR",
];

/// The variables the reference client passes to a `cli` command under Windows when the
/// template names none (`_DEFAULT_INHERITED_KEYS_WINDOWS`, read on 2026-11-24): they already
/// hold where the tool finds its hosts (`LOCALAPPDATA`, `TEMP`).
pub const WINDOWS_INHERITED_VARIABLES: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "USERNAME",
    "USERDOMAIN",
    "COMPUTERNAME",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "ALLUSERSPROFILE",
    "PUBLIC",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "OS",
    "PROCESSOR_ARCHITECTURE",
    "PROCESSOR_IDENTIFIER",
    "PROCESSOR_LEVEL",
    "PROCESSOR_REVISION",
    "NUMBER_OF_PROCESSORS",
    "PSMODULEPATH",
    "LOGONSERVER",
    "SESSIONNAME",
    "USERDNSDOMAIN",
];

/// The system the client of a manual runs on: it decides how the `cli` template passes the
/// arguments and which variables it passes on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClientSystem {
    /// macOS, Linux and the other Unix systems: the client runs the command with bash; the
    /// arguments are one argument of the program.
    Unix,
    /// Windows: the client runs the command with Windows PowerShell, which does not keep the
    /// quotes inside an argument of a native program; the arguments go through the standard
    /// input (`--args -`), in UTF-8.
    Windows,
}

impl ClientSystem {
    /// The system this tool is built for: the client of a manual runs beside it. The default
    /// of `UtcpEndpoints`, and the one choice of this crate made by the platform: both
    /// branches compile everywhere, and another system is chosen by `with_system`.
    pub const fn of_this_build() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }

    /// The variables the engine reads on this system to find the folders of the user.
    pub const fn folder_variables(self) -> &'static [&'static str] {
        match self {
            Self::Unix => UNIX_FOLDER_VARIABLES,
            Self::Windows => WINDOWS_FOLDER_VARIABLES,
        }
    }

    /// The variables the reference client passes on, completed by every variable the engine
    /// reads to find its folders (`folder_variables`).
    pub const fn inherited_variables(self) -> &'static [&'static str] {
        match self {
            Self::Unix => UNIX_INHERITED_VARIABLES,
            Self::Windows => WINDOWS_INHERITED_VARIABLES,
        }
    }
}

/// Whether `program` is one word the shells of the clients read as itself: letters, digits,
/// `_ . / -`, not starting with `-`, after an optional Windows drive written `X:/`.
fn plain_program(program: &str) -> bool {
    let bytes = program.as_bytes();
    let rest = match bytes {
        [drive, b':', b'/', rest @ ..] if drive.is_ascii_alphabetic() => rest,
        _ => bytes,
    };
    !rest.is_empty()
        && rest.first() != Some(&b'-')
        && rest
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_./-".contains(byte))
}

impl HttpEndpoint {
    /// The server at `address`, refused unless it is a port of `127.0.0.1`: another form of
    /// the loopback (`127.x.y.z`, `::1`) is refused too.
    pub fn loopback(address: SocketAddr) -> Result<Self, CommandError> {
        if address.ip() == IpAddr::V4(Ipv4Addr::LOCALHOST) && address.port() != 0 {
            Ok(Self { address })
        } else {
            Err(refusal(
                codes::INVALID_ARGUMENTS,
                &NOT_LOOPBACK,
                "address",
                address.to_string(),
            ))
        }
    }

    /// The address.
    pub const fn address(self) -> SocketAddr {
        self.address
    }
}

/// What a manual offers: the templates asked for, the HTTP server when it is on, the program
/// of the `cli` template, the system of the client and the variables it passes on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UtcpEndpoints {
    templates: TemplateSet,
    http: Option<HttpEndpoint>,
    program: String,
    system: ClientSystem,
    inherited: Vec<String>,
    /// Whether `inherited` is a list chosen by `with_inherited_variables`, which a later choice
    /// of the system keeps.
    inherited_chosen: bool,
}

/// The names `names`, owned.
fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

impl UtcpEndpoints {
    /// The templates `templates`, HTTP off, the program [`PROGRAM`], a client on the system
    /// of this build, with its variables.
    pub fn new(templates: TemplateSet) -> Self {
        let system = ClientSystem::of_this_build();
        Self {
            templates,
            http: None,
            program: PROGRAM.to_owned(),
            system,
            inherited: owned(system.inherited_variables()),
            inherited_chosen: false,
        }
    }

    /// The same, with the HTTP server of the tool on, at `http`.
    #[must_use]
    pub fn with_http(mut self, http: HttpEndpoint) -> Self {
        self.http = Some(http);
        self
    }

    /// The same, for a client on `system`, with the variables of that system; a list chosen
    /// by `with_inherited_variables`, before or after, is kept.
    #[must_use]
    pub fn with_system(mut self, system: ClientSystem) -> Self {
        self.system = system;
        if !self.inherited_chosen {
            self.inherited = owned(system.inherited_variables());
        }
        self
    }

    /// The same, with the `cli` template passing on exactly `variables` (they replace the
    /// client's list: it must be complete); refused unless each is a name of variable.
    pub fn with_inherited_variables(mut self, variables: &[&str]) -> Result<Self, CommandError> {
        let named = |variable: &&str| {
            !variable.is_empty()
                && variable
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_()".contains(&byte))
        };
        if let Some(refused) = variables.iter().find(|variable| !named(variable)) {
            return Err(refusal(
                codes::INVALID_ARGUMENTS,
                &VARIABLE_NOT_A_NAME,
                "variable",
                (*refused).to_owned(),
            ));
        }
        self.inherited = owned(variables);
        self.inherited_chosen = true;
        Ok(self)
    }

    /// The same, with the `cli` template running `program`: refused unless the shell of a
    /// client reads it as one word, the same on every system.
    pub fn with_program(mut self, program: &str) -> Result<Self, CommandError> {
        if !plain_program(program) {
            return Err(refusal(
                codes::INVALID_ARGUMENTS,
                &PROGRAM_NOT_A_WORD,
                "program",
                program.to_owned(),
            ));
        }
        program.clone_into(&mut self.program);
        Ok(self)
    }

    /// The templates asked for.
    pub const fn templates(&self) -> TemplateSet {
        self.templates
    }

    /// The HTTP server of the tool, when it is on.
    pub const fn http(&self) -> Option<HttpEndpoint> {
        self.http
    }

    /// The program of the `cli` template.
    pub fn program(&self) -> &str {
        &self.program
    }

    /// The system of the client.
    pub const fn system(&self) -> ClientSystem {
        self.system
    }

    /// The variables the `cli` template passes on.
    pub fn inherited_variables(&self) -> &[String] {
        &self.inherited
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv6Addr;

    use super::*;

    /// `Template::ALL` lists every template once, in order:
    /// the members of `TemplateSet`.
    #[test]
    fn every_template_is_listed() {
        t3dd_base::test_support::lists_every_variant(Template::Cli, &Template::ALL, |template| {
            match template {
                Template::Cli => Some(Template::Http),
                Template::Http => Some(Template::Sse),
                Template::Sse => None,
            }
        });
    }

    #[test]
    fn template_names_round_trip() {
        for template in Template::ALL {
            assert_eq!(Template::from_name(template.as_str()), Some(template));
        }
        assert_eq!(Template::from_name("mcp"), None);
    }

    #[test]
    fn template_set_holds_what_it_was_given() {
        let set = TemplateSet::NONE.with(Template::Cli).with(Template::Sse);
        assert!(set.contains(Template::Cli) && set.contains(Template::Sse));
        assert!(!set.contains(Template::Http));
        assert!(TemplateSet::NONE.is_empty() && !set.is_empty());
        assert_eq!(TemplateSet::default(), TemplateSet::NONE);
    }

    #[test]
    fn http_endpoint_is_on_127_0_0_1_only() {
        let port = 7400;
        let local = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
        assert_eq!(
            HttpEndpoint::loopback(local)
                .map(HttpEndpoint::address)
                .ok(),
            Some(local)
        );
        for refused in [
            // Other forms of the loopback: the reference client and the OpenAPI form of the
            // catalogue name 127.0.0.1 only.
            SocketAddr::new(IpAddr::V4(Ipv4Addr::new(127, 3, 2, 1)), port),
            SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port),
            SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port),
            SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 2)), port),
            SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), port),
            SocketAddr::new(IpAddr::V6(Ipv4Addr::LOCALHOST.to_ipv6_mapped()), port),
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        ] {
            let error = HttpEndpoint::loopback(refused).err();
            assert_eq!(
                error.as_ref().map(CommandError::code),
                Some(codes::INVALID_ARGUMENTS),
                "{refused}"
            );
            assert_eq!(
                error.map(|error| error.0.message.template().hint_command),
                Some(Some(t3dd_command::grammar::cited_below::HTTP_STATUS))
            );
        }
    }

    #[test]
    fn program_is_one_plain_word() -> Result<(), CommandError> {
        let endpoints = UtcpEndpoints::new(TemplateSet::NONE.with(Template::Cli));
        assert_eq!(endpoints.program(), PROGRAM);
        let built = endpoints.clone().with_program("../target/debug/t3dd")?;
        assert_eq!(built.program(), "../target/debug/t3dd");
        let on_windows = endpoints.clone().with_program("C:/tools/t3dd.exe")?;
        assert_eq!(on_windows.program(), "C:/tools/t3dd.exe");
        for refused in [
            "",
            "-x",
            "t3dd call",
            "t3dd;rm",
            "$(x)",
            "`x`",
            "a'b",
            "C:\\t3dd",
            "é",
            "C:/",
            "C:/-x",
            "C:t3dd",
            "1:/t3dd",
            "a/b:/t3dd",
        ] {
            assert_eq!(
                endpoints
                    .clone()
                    .with_program(refused)
                    .err()
                    .map(|error| error.code()),
                Some(codes::INVALID_ARGUMENTS),
                "{refused}"
            );
        }
        Ok(())
    }

    #[test]
    fn the_cli_template_passes_on_every_folder_the_engine_reads() {
        for system in [ClientSystem::Unix, ClientSystem::Windows] {
            for variable in system.folder_variables() {
                assert!(
                    system.inherited_variables().contains(variable),
                    "{system:?}: {variable}"
                );
            }
        }
        for variable in [
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "XDG_RUNTIME_DIR",
        ] {
            assert!(UNIX_FOLDER_VARIABLES.contains(&variable), "{variable}");
        }
        for variable in ["APPDATA", "LOCALAPPDATA"] {
            assert!(WINDOWS_FOLDER_VARIABLES.contains(&variable), "{variable}");
        }
    }

    #[test]
    fn the_client_system_chooses_the_variables() -> Result<(), CommandError> {
        let endpoints = UtcpEndpoints::new(TemplateSet::NONE.with(Template::Cli));
        assert_eq!(endpoints.system(), ClientSystem::of_this_build());
        assert_eq!(
            endpoints.inherited_variables(),
            ClientSystem::of_this_build().inherited_variables()
        );
        let unix = endpoints.clone().with_system(ClientSystem::Unix);
        for variable in ["PATH", "HOME", "TMPDIR", "XDG_RUNTIME_DIR"] {
            assert!(
                unix.inherited_variables()
                    .iter()
                    .any(|name| name == variable)
            );
        }
        let windows = unix.with_system(ClientSystem::Windows);
        for variable in [
            "PATH",
            "PATHEXT",
            "LOCALAPPDATA",
            "TEMP",
            "PROGRAMFILES(X86)",
        ] {
            assert!(
                windows
                    .inherited_variables()
                    .iter()
                    .any(|name| name == variable)
            );
        }
        let chosen = windows.with_inherited_variables(&["PATH", "T3DD_HOME"])?;
        assert_eq!(chosen.inherited_variables(), ["PATH", "T3DD_HOME"]);
        // A system chosen after the list keeps the list.
        let moved = chosen.clone().with_system(ClientSystem::Unix);
        assert_eq!(moved.inherited_variables(), ["PATH", "T3DD_HOME"]);
        for refused in ["", "A B", "A=B", "$X"] {
            assert_eq!(
                chosen
                    .clone()
                    .with_inherited_variables(&["PATH", refused])
                    .err()
                    .map(|error| error.code()),
                Some(codes::INVALID_ARGUMENTS),
                "{refused}"
            );
        }
        Ok(())
    }
}
