//! The grammar of the names, for every design (docs/design/commandes.md §9.3): commands,
//! topics, codes and settings share one space of domains. The lists of the domains of the
//! foundation, of the tool and of the repository's tooling, the reserved domains and the
//! subdomains ceded to a module are published here, their one copy: the freeze of the
//! registry, `project.module.check` and `dev.crate_graph.check` read them.

/// The longest name of a command or a topic, in bytes: a contract of naming, checked by
/// test; changing it is an amendment of the design.
pub const NAME_MAX_BYTES: usize = 64;

/// The longest `summary` of a command, in characters: a contract of the catalogue (the
/// compact index and the first call of the `search` mode depend on it).
pub const SUMMARY_MAX_CHARS: usize = 100;

/// The most segments of a name: a domain, at most two subdomains, the verb.
pub const NAME_MAX_SEGMENTS: usize = 4;

/// The closed list of verbs, each with one meaning. It grows only by amendment.
pub const VERBS: &[&str] = &[
    "get",
    "list",
    "search",
    "describe",
    "read",
    "set",
    "create",
    "destroy",
    "add",
    "remove",
    "open",
    "close",
    "save",
    "save_as",
    "run",
    "stop",
    "pause",
    "resume",
    "step",
    "wait",
    "cancel",
    "enable",
    "disable",
    "export",
    "import",
    "generate",
    "reload",
    "undo",
    "redo",
    "reread",
    "restore",
    "call",
    "launch",
    "diff",
    "migrate",
    "validate",
    "check",
    "measure",
    "trim",
    "clear",
    "simulate",
    "suggest",
    "subscribe",
    "unsubscribe",
    "approve",
    "reject",
    "status",
    "info",
    "load",
    "unload",
    "merge",
    "move",
];

/// The domains of the foundation: owned by the crates of the foundation, never by a module.
pub const CORE_DOMAINS: &[&str] = &[
    "command",
    "job",
    "event",
    "session",
    "script",
    "gesture",
    "confirmation",
    "module",
    "journal",
    "memory",
    "error",
    "name",
    "engine",
    "profiling",
    "base",
    "math",
    "id",
    "task",
    "ecs",
    "entity",
    "component",
    "world",
    "system",
    "history",
    "backup",
    "persist",
    "play",
    "frame",
    "setting",
];

/// The domains of the `t3dd` tool, served outside any host.
pub const TOOL_DOMAINS: &[&str] = &["project", "host", "mcp", "utcp", "http", "cli"];

/// The domain of the repository's tooling (`cargo xtask`).
pub const DEV_DOMAIN: &str = "dev";

/// The reserved domains and the module each belongs to, word for word and in the order of
/// the modules of docs/design/core.md §3.2. A reserved domain is taken by its module only.
pub const RESERVED_DOMAINS: &[(&str, &str)] = &[
    ("anim", "anim"),
    ("audio", "audio"),
    ("npc", "npc"),
    ("nav", "nav"),
    ("crowd", "crowd"),
    ("debug", "debug"),
    ("inspect", "debug"),
    ("trace", "debug"),
    ("replay", "debug"),
    ("console", "console"),
    ("render", "render"),
    ("net", "net"),
    ("ui", "ui"),
    ("effects", "effects"),
    ("input", "input"),
    ("water", "water"),
    ("traffic", "traffic"),
    ("editor", "editor"),
];

/// The subdomains of the foundation's domain `world` ceded to the module `world` (DEC-218):
/// the one exception to "the domain of a module is its name".
pub const CEDED_SUBDOMAINS: &[(&str, &str)] = &[
    ("world.cell", "world"),
    ("world.source", "world"),
    ("world.layer", "world"),
    ("world.seed", "world"),
    ("world.delta", "world"),
];

/// What is wrong with a name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NameFault {
    /// Longer than `NAME_MAX_BYTES`.
    TooLong,
    /// Fewer than two segments, or more than `NAME_MAX_SEGMENTS`.
    Segments,
    /// A segment outside `[a-z][a-z0-9_]*`.
    Segment,
    /// The last segment is no verb of `VERBS`, alone or followed by `_object`.
    Verb,
}

impl NameFault {
    /// What the fault means, for a message: the limits said from their constants.
    pub fn reason(self) -> String {
        match self {
            Self::TooLong => format!("a name holds at most {NAME_MAX_BYTES} bytes"),
            Self::Segments => format!(
                "a name is `domain.verb`, with at most {} subdomains between them",
                NAME_MAX_SEGMENTS - 2
            ),
            Self::Segment => {
                "each segment of a name is lower snake_case: `[a-z][a-z0-9_]*`".to_owned()
            }
            Self::Verb => {
                "the last segment is a verb of the closed list, alone or as `verb_object`"
                    .to_owned()
            }
        }
    }
}

/// Whether `segment` is a verb of the list, alone or as `verb_object`.
pub fn is_verb_segment(segment: &str) -> bool {
    VERBS.iter().any(|verb| {
        segment == *verb
            || segment
                .strip_prefix(verb)
                .and_then(|rest| rest.strip_prefix('_'))
                .is_some_and(|object| !object.is_empty())
    })
}

/// Checks the name of a command against the grammar.
pub fn check_command_name(name: &str) -> Result<(), NameFault> {
    check_segments(name)?;
    let verb = name.rsplit('.').next().unwrap_or_default();
    if is_verb_segment(verb) {
        Ok(())
    } else {
        Err(NameFault::Verb)
    }
}

/// Checks the name of a topic: `domain[.subdomain].event`, the event a past participle or a
/// noun (not checked: no closed list of them).
pub fn check_topic_name(name: &str) -> Result<(), NameFault> {
    check_segments(name)
}

/// Checks the length and the segments of a dotted name.
fn check_segments(name: &str) -> Result<(), NameFault> {
    if name.len() > NAME_MAX_BYTES {
        return Err(NameFault::TooLong);
    }
    let count = name.split('.').count();
    if !(2..=NAME_MAX_SEGMENTS).contains(&count) {
        return Err(NameFault::Segments);
    }
    if name.split('.').all(t3dd_base::is_name_segment) {
        Ok(())
    } else {
        Err(NameFault::Segment)
    }
}

/// The domain of a name: its first segment.
pub fn domain_of(name: &str) -> &str {
    name.split_once('.').map_or(name, |(domain, _)| domain)
}

/// The module a reserved domain belongs to.
pub fn reserved_owner(domain: &str) -> Option<&'static str> {
    RESERVED_DOMAINS
        .iter()
        .find(|(reserved, _)| *reserved == domain)
        .map(|(_, owner)| *owner)
}

/// The module a ceded subdomain belongs to, when `name` lies in one.
pub fn ceded_owner(name: &str) -> Option<(&'static str, &'static str)> {
    CEDED_SUBDOMAINS
        .iter()
        .find(|(subdomain, _)| {
            name.strip_prefix(subdomain)
                .is_some_and(|rest| rest.starts_with('.'))
        })
        .copied()
}

/// Whether `domain` belongs to the foundation.
pub fn is_core_domain(domain: &str) -> bool {
    CORE_DOMAINS.contains(&domain)
}

/// Whether `domain` belongs to the `t3dd` tool or to the repository's tooling.
pub fn is_tool_domain(domain: &str) -> bool {
    TOOL_DOMAINS.contains(&domain) || domain == DEV_DOMAIN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_grammar() {
        for good in [
            "frame.step",
            "event.list_topics",
            "setting.platform.match.set",
            "command.time_base.list",
            "scene.save_as",
            "world.cell.load",
        ] {
            assert_eq!(check_command_name(good), Ok(()), "{good}");
        }
        assert_eq!(check_command_name("frame"), Err(NameFault::Segments));
        assert_eq!(check_command_name("a.b.c.d.step"), Err(NameFault::Segments));
        assert_eq!(check_command_name("Frame.step"), Err(NameFault::Segment));
        assert_eq!(check_command_name("frame.jump"), Err(NameFault::Verb));
        assert_eq!(check_command_name("frame.step_"), Err(NameFault::Verb));
        assert_eq!(check_command_name("world.cell.state"), Err(NameFault::Verb));
        let long = format!("a.{}", "x".repeat(NAME_MAX_BYTES));
        assert_eq!(check_command_name(&long), Err(NameFault::TooLong));
    }

    #[test]
    fn verbs_are_unique_and_segments() {
        for (rank, verb) in VERBS.iter().enumerate() {
            assert!(t3dd_base::is_name_segment(verb));
            assert!(!VERBS[rank + 1..].contains(verb), "{verb} twice");
        }
    }

    #[test]
    fn domain_lists_are_disjoint() {
        for domain in CORE_DOMAINS {
            assert!(!TOOL_DOMAINS.contains(domain) && *domain != DEV_DOMAIN);
            assert!(reserved_owner(domain).is_none(), "{domain}");
        }
        assert_eq!(reserved_owner("trace"), Some("debug"));
        assert_eq!(
            ceded_owner("world.cell.load"),
            Some(("world.cell", "world"))
        );
        assert_eq!(ceded_owner("world.cellar.load"), None);
        assert_eq!(ceded_owner("world.status"), None);
    }
}
