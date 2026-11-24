//! How a client reaches the commands of a manual (docs/design/commandes.md §3.12.3): the
//! templates asked for (`cli`, `http`, `sse`), the address of the HTTP server of the tool when
//! it is on, and the program the `cli` template runs. Each value is checked once, when it is
//! made, so that a manual is never written with an address off the loopback or a program the
//! shell of a client would read as more than one word.

use std::net::SocketAddr;

use t3dd_base::MessageTemplate;
use t3dd_command::{CommandError, codes};

use crate::refusal::refusal;

/// The program the `cli` template runs: the tool, found on the `PATH` of the client.
pub const PROGRAM: &str = "t3dd";

/// A way of calling a command that a manual can write.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Template {
    /// `t3dd call <name> --args <json>`: runs without a server.
    Cli,
    /// `POST /v1/commands/<name>` on the HTTP server of the tool, when it is on.
    Http,
    /// The same route read as a stream of server-sent events, for the command that streams.
    Sse,
}

impl Template {
    /// Every template, in the order a manual lists its protocols.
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

    /// The bit of the template in a [`TemplateSet`].
    const fn bit(self) -> u8 {
        match self {
            Self::Cli => 1,
            Self::Http => 1 << 1,
            Self::Sse => 1 << 2,
        }
    }
}

/// A set of templates: those asked for, or those a manual uses.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TemplateSet(u8);

impl TemplateSet {
    /// No template.
    pub const EMPTY: Self = Self(0);

    /// The set with `template` added.
    #[must_use]
    pub const fn with(self, template: Template) -> Self {
        Self(self.0 | template.bit())
    }

    /// Whether the set holds `template`.
    pub const fn contains(self, template: Template) -> bool {
        self.0 & template.bit() != 0
    }

    /// Whether the set holds no template.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// The HTTP server of the tool: an address of the loopback, written literally in each
/// template, the only plain HTTP the reference client accepts (§3.9.1: HTTP is local in P1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HttpEndpoint {
    address: SocketAddr,
}

/// The refusal of an address off the loopback, or of no port.
static NOT_LOOPBACK: MessageTemplate = MessageTemplate::checked(
    "the HTTP server of the tool is not on a port of the loopback: {address}",
    &["address"],
    Some("the tool serves HTTP on the loopback only; read its address from http.status"),
    Some("http.status"),
);

/// The refusal of a program the shell of a client would not read as one word.
static PROGRAM_NOT_A_WORD: MessageTemplate = MessageTemplate::checked(
    "the program of the cli template is not one plain word: {program}",
    &["program"],
    Some("name the tool by letters, digits, '_', '.', '/' and '-' only, not starting with '-'"),
    None,
);

impl HttpEndpoint {
    /// The server at `address`, refused unless it is a port of the loopback.
    pub fn loopback(address: SocketAddr) -> Result<Self, CommandError> {
        if address.ip().is_loopback() && address.port() != 0 {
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
/// of the `cli` template.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UtcpEndpoints {
    templates: TemplateSet,
    http: Option<HttpEndpoint>,
    program: String,
}

impl UtcpEndpoints {
    /// The templates `templates`, HTTP off, the program [`PROGRAM`].
    pub fn new(templates: TemplateSet) -> Self {
        Self {
            templates,
            http: None,
            program: PROGRAM.to_owned(),
        }
    }

    /// The same, with the HTTP server of the tool on, at `http`.
    #[must_use]
    pub fn with_http(mut self, http: HttpEndpoint) -> Self {
        self.http = Some(http);
        self
    }

    /// The same, with the `cli` template running `program`: refused unless the shell of a
    /// client reads it as one word, the same on every system.
    pub fn with_program(mut self, program: &str) -> Result<Self, CommandError> {
        let plain = !program.is_empty()
            && !program.starts_with('-')
            && program
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_./-".contains(&byte));
        if !plain {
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
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use super::*;

    #[test]
    fn template_names_round_trip() {
        for template in Template::ALL {
            assert_eq!(Template::from_name(template.as_str()), Some(template));
        }
        assert_eq!(Template::from_name("mcp"), None);
    }

    #[test]
    fn template_set_holds_what_it_was_given() {
        let set = TemplateSet::EMPTY.with(Template::Cli).with(Template::Sse);
        assert!(set.contains(Template::Cli) && set.contains(Template::Sse));
        assert!(!set.contains(Template::Http));
        assert!(TemplateSet::EMPTY.is_empty() && !set.is_empty());
        assert_eq!(TemplateSet::default(), TemplateSet::EMPTY);
    }

    #[test]
    fn http_endpoint_is_on_the_loopback_only() {
        let port = 7400;
        for loopback in [
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V4(Ipv4Addr::new(127, 3, 2, 1)),
            IpAddr::V6(Ipv6Addr::LOCALHOST),
        ] {
            let endpoint = HttpEndpoint::loopback(SocketAddr::new(loopback, port));
            assert_eq!(
                endpoint.map(HttpEndpoint::address).ok(),
                Some(SocketAddr::new(loopback, port))
            );
        }
        for refused in [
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
                Some(Some("http.status"))
            );
        }
    }

    #[test]
    fn program_is_one_plain_word() -> Result<(), CommandError> {
        let endpoints = UtcpEndpoints::new(TemplateSet::EMPTY.with(Template::Cli));
        assert_eq!(endpoints.program(), PROGRAM);
        let built = endpoints.clone().with_program("../target/debug/t3dd")?;
        assert_eq!(built.program(), "../target/debug/t3dd");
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
}
