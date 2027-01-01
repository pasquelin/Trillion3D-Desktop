//! The grammar of the names, for every design (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/012-commandes-surface-de-commande.md §9.3): commands,
//! topics, codes and settings share one space of domains. The lists of the domains of the
//! foundation, of the tool and of the repository's tooling, the reserved domains and the
//! subdomains ceded to a module are published here, their one copy: the freeze of the
//! registry, `project.module.check` and `dev.crate_graph.check` read them. The checks the
//! macros of the commands make at compile time (a verb, a field, a path at the first level)
//! are constant functions here, the one copy of each rule.

use t3dd_reflect::{FieldDesc, FieldFlags, TypeDesc, TypeKind};

/// The longest name of a command or a topic, in bytes: the foundation's longest name, a contract
/// of naming checked by test; changing it is an amendment of the design.
pub use t3dd_base::NAME_MAX_BYTES;

/// Whether two texts are the same, byte for byte, in a constant: a set checks with it, at
/// compile time, that a topic named by the path of its constant meets no other topic of the set.
pub use t3dd_base::same_text;

/// Fixed (format): the longest `summary` of a command, in characters: a contract of the
/// catalogue (the compact index and the first call of the `search` mode depend on it).
pub const SUMMARY_MAX_CHARS: usize = 100;

/// Fixed (format): the most segments of a name: a domain, at most two subdomains, the verb.
pub const NAME_MAX_SEGMENTS: usize = 4;

/// The fewest segments of a name: a domain, then a verb or an event; the foundation's, for every
/// dotted name of the engine.
pub const NAME_MIN_SEGMENTS: usize = t3dd_base::DOTTED_NAME_MIN_SEGMENTS;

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
    "copy",
    "request",
    "capture",
    "replay",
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
pub const TOOL_DOMAINS: &[&str] = &[
    "project",
    "host",
    "mcp",
    "utcp",
    "http",
    "cli",
    "shader_build",
];

/// The domain of the repository's tooling (`cargo xtask`).
pub const DEV_DOMAIN: &str = "dev";

/// Fixed (structure): what follows `cargo` to call the repository's tooling, the alias the
/// Cargo configuration of the workspace declares: a word of the protocol between the tooling
/// and the programs that run it (the tool `t3dd`, the editor).
pub const TOOL_ALIAS: &str = "xtask";

/// Fixed (structure): the entry point of the tooling that writes its catalogue.
pub const CATALOG_ENTRY: &str = "catalog";

/// Fixed (structure): the entry point of the tooling that runs one command.
pub const CALL_ENTRY: &str = "call";

/// Fixed (structure): the option of a call that carries the arguments, as one JSON object.
pub const ARGS_OPTION: &str = "--args";

/// Fixed (structure): the option of a call that carries one value of an argument, followed by
/// the name of the argument and the value, repeated for each value of a list.
pub const ARG_OPTION: &str = "--arg";

/// Fixed (structure): the option of a call that asks for its dry run: the plan, nothing done.
/// A flag, without a value.
pub const DRY_RUN_OPTION: &str = "--dry-run";

/// Fixed (format): the name of the tool that drives a host from outside, written once: its
/// program on the search path (`t3dd_cli`, which names its binary so in its manifest), the name
/// it gives itself when it greets a host, the name its server of MCP gives of itself and the key
/// of that server in the configuration of a client, the program and the provider a manual of
/// UTCP names. Each of those surfaces takes it from here.
pub const TOOL_NAME: &str = "t3dd";

/// Fixed (structure): the pairs of fields an event of the tooling carries to say its progress,
/// each a rank counted from 1 (a step ended) and the number of them: the ratio of a progress
/// is the rank over the number.
pub const PROGRESS_PAIRS: &[(&str, &str)] = &[
    ("step", "steps"),
    ("trial", "trials"),
    ("project", "projects"),
    ("point", "points"),
];

/// Fixed (format): the module `net`, owner of the reserved domain of its name, not yet
/// declared: the facade takes this constant for the module the roles played with others need,
/// so that the name is written once.
pub const NET_MODULE: t3dd_base::ModuleName = t3dd_base::ModuleName("net");

/// Fixed (format): the module `input`, owner of the reserved domain of its name, which this
/// crate does not see: the module takes this constant as its name (`t3dd_input::MODULE_NAME`),
/// so that the name is written once.
pub const INPUT_MODULE: t3dd_base::ModuleName = t3dd_base::ModuleName("input");

/// Fixed (format): the module `editor`, owner of the reserved domain of its name, which this
/// crate does not see: the editor takes this constant as the module of its commands, so that
/// the name is written once.
pub const EDITOR_MODULE: t3dd_base::ModuleName = t3dd_base::ModuleName("editor");

/// The reserved domains and the module each belongs to, word for word and in the order of
/// the modules of docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/003-core-architecture.md §3.2. A reserved domain is taken by its module only.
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
    (NET_MODULE.0, NET_MODULE.0),
    ("ui", "ui"),
    ("effects", "effects"),
    (INPUT_MODULE.0, INPUT_MODULE.0),
    ("water", "water"),
    ("traffic", "traffic"),
    (EDITOR_MODULE.0, EDITOR_MODULE.0),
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
                NAME_MAX_SEGMENTS - NAME_MIN_SEGMENTS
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

/// Whether `segment` is a verb of the list, alone or as `verb_object`. A constant function:
/// the macros of the commands check a name with it at compile time.
pub const fn is_verb_segment(segment: &str) -> bool {
    let segment = segment.as_bytes();
    let mut rank = 0;
    while rank < VERBS.len() {
        let verb = VERBS[rank].as_bytes();
        if segment.len() >= verb.len() {
            let (head, object) = segment.split_at(verb.len());
            if t3dd_base::same_text(head, verb) && matches!(object, [] | [b'_', _, ..]) {
                return true;
            }
        }
        rank += 1;
    }
    false
}

/// The argument of a gesture command that opens, feeds and closes its gesture
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md §3.18.6, §3.3).
pub const GESTURE_PHASE_FIELD: &str = "phase";

/// Fixed (format): the variants of the argument `phase`, in their order: their ranks are
/// what the boundary reads.
pub const GESTURE_PHASES: [&str; 3] = ["begin", "update", "end"];

/// Fixed (format): the rank of `update` among `GESTURE_PHASES`; the boundary reads `begin`
/// (rank 0) as it.
pub const GESTURE_UPDATE: usize = 1;

/// Fixed (format): the rank of `end` among `GESTURE_PHASES`.
pub const GESTURE_END: usize = 2;

// The ranks the boundary reads are those of the variants, or the crate does not build.
const _: () = assert!(
    t3dd_base::same_text(GESTURE_PHASES[GESTURE_UPDATE].as_bytes(), b"update")
        && t3dd_base::same_text(GESTURE_PHASES[GESTURE_END].as_bytes(), b"end"),
    "GESTURE_UPDATE and GESTURE_END are the ranks of `update` and `end` in GESTURE_PHASES",
);

/// Whether `desc`, the type of the argument `phase` of a gesture command, is a choice of
/// exactly the variants of `GESTURE_PHASES`, without data, in their order. A constant
/// function: the macros of the commands check it at compile time, the registry again when a
/// set enters it.
pub const fn is_gesture_phase(desc: &TypeDesc) -> bool {
    if !matches!(desc.kind, TypeKind::Enum) || desc.variants.len() != GESTURE_PHASES.len() {
        return false;
    }
    let mut rank = 0;
    while rank < GESTURE_PHASES.len() {
        let variant = &desc.variants[rank];
        if !variant.fields.is_empty()
            || !t3dd_base::same_text(variant.name.as_bytes(), GESTURE_PHASES[rank].as_bytes())
        {
            return false;
        }
        rank += 1;
    }
    true
}

/// Whether the type of `desc` has a field named `name`: what a gesture command is checked
/// for, its argument `phase`, at compile time.
pub const fn has_field(desc: &TypeDesc, name: &str) -> bool {
    let fields = desc.fields;
    let mut rank = 0;
    while rank < fields.len() {
        if t3dd_base::same_text(fields[rank].name.as_bytes(), name.as_bytes()) {
            return true;
        }
        rank += 1;
    }
    false
}

/// Whether a field of the type of `desc`, or a field of one of its variants, is flagged a
/// path (`FieldFlags::PATH`): the first level only, which compile time can read; the
/// registry looks deeper when a set enters it.
pub const fn takes_path_at_first_level(desc: &TypeDesc) -> bool {
    if flags_path(desc.fields) {
        return true;
    }
    let mut rank = 0;
    while rank < desc.variants.len() {
        if flags_path(desc.variants[rank].fields) {
            return true;
        }
        rank += 1;
    }
    false
}

/// Whether a field of `fields` is flagged a path.
const fn flags_path(fields: &[FieldDesc]) -> bool {
    let mut rank = 0;
    while rank < fields.len() {
        if fields[rank].flags.contains(FieldFlags::PATH) {
            return true;
        }
        rank += 1;
    }
    false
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
/// noun (not checked: no closed list of them). A constant function: a set checks with it, at
/// compile time, a topic named by the path of its constant.
pub const fn check_topic_name(name: &str) -> Result<(), NameFault> {
    check_segments(name)
}

/// Checks the length and the segments of a dotted name.
const fn check_segments(name: &str) -> Result<(), NameFault> {
    if name.len() > NAME_MAX_BYTES {
        return Err(NameFault::TooLong);
    }
    let count = segment_count(name);
    if count < NAME_MIN_SEGMENTS || count > NAME_MAX_SEGMENTS {
        return Err(NameFault::Segments);
    }
    // Each segment `[a-z][a-z0-9_]*`: the foundation's grammar of a dotted name.
    if t3dd_base::is_dotted_name(name) {
        Ok(())
    } else {
        Err(NameFault::Segment)
    }
}

/// The segments of a dotted name: its dots, plus one.
const fn segment_count(name: &str) -> usize {
    let bytes = name.as_bytes();
    let mut count = 1;
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'.' {
            count += 1;
        }
        at += 1;
    }
    count
}

/// The domain of a name: its first segment. A constant function: a list of domains written in a
/// constant takes the domain of a declared name from it, never writes it a second time.
pub const fn domain_of(name: &str) -> &str {
    let bytes = name.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'.' {
            return name.split_at(at).0;
        }
        at += 1;
    }
    name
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

/// The names of the commands that a crate cites below the crate that declares them, held once,
/// here, in the lowest crate that every citer and every declaring crate see. A crate that sees
/// the declaration takes the name of its command, `<Function>Command::NAME`; one that does not
/// takes it from here, and the declaring crate checks beside its declaration, by
/// `t3dd_base::named_below!`, that each is the name it declares: a renaming on one side alone
/// does not compile (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md`, §4).
pub mod cited_below {
    /// `setting.get`, declared by `t3dd_settings`: the hint of a batch too long.
    pub const SETTING_GET: &str = "setting.get";
    /// `module.list`, declared by `t3dd_module`: the hint of a world without the state a
    /// command reads.
    pub const MODULE_LIST: &str = "module.list";
    /// `frame.track.list`, declared by `t3dd_frame`: the hint of a command called off a track.
    pub const FRAME_TRACK_LIST: &str = "frame.track.list";
    /// `memory.status`, declared by the facade: the hint of a reservation refused.
    pub const MEMORY_STATUS: &str = "memory.status";
    /// `name.status`, declared by the facade: the hint of a table of names full.
    pub const NAME_STATUS: &str = "name.status";
    /// `engine.loading.status`, declared by the facade: the hint of a loading that waits.
    pub const ENGINE_LOADING_STATUS: &str = "engine.loading.status";
    /// `journal.read`, declared by the facade: the hint of a fault the journal tells.
    pub const JOURNAL_READ: &str = "journal.read";
    /// `http.status`, declared by the `t3dd` tool: where a client reads the address of its
    /// server.
    pub const HTTP_STATUS: &str = "http.status";
    /// `http.enable`, declared by the `t3dd` tool: the call that opens its server.
    pub const HTTP_ENABLE: &str = "http.enable";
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

    /// The types the descriptions below name.
    struct Plain;
    struct Path;
    struct Choice;
    const PLAIN: &[FieldDesc] = &[FieldDesc::of::<u32>("phase")];
    const PATH: &[FieldDesc] = &[FieldDesc::of::<u32>("sound").with_flags(FieldFlags::PATH)];
    const PLAIN_DESC: TypeDesc = TypeDesc::structure(
        core::any::TypeId::of::<Plain>(),
        "demo.plain",
        1,
        PLAIN,
        None,
    );
    const PATH_DESC: TypeDesc =
        TypeDesc::structure(core::any::TypeId::of::<Path>(), "demo.path", 1, PATH, None);
    const VARIANTS: &[t3dd_reflect::VariantDesc] = &[
        t3dd_reflect::VariantDesc::unit("none"),
        t3dd_reflect::VariantDesc::with_named("named", PATH),
    ];
    const VARIANT_DESC: TypeDesc = TypeDesc::enumeration(
        core::any::TypeId::of::<Choice>(),
        "demo.choice",
        1,
        VARIANTS,
        None,
    );

    // What the macros of the commands ask at compile time.
    const _: () = assert!(is_verb_segment("save_as") && has_field(&PLAIN_DESC, "phase"));

    #[test]
    fn checks_of_compile_time_follow_the_rules() {
        for (segment, verb) in [
            ("step", true),
            ("save_as", true),
            ("list_topics", true),
            ("step_", false),
            ("stepped", false),
            ("jump", false),
            ("", false),
        ] {
            assert_eq!(is_verb_segment(segment), verb, "{segment}");
            assert_eq!(
                check_command_name(&format!("demo.{segment}")).is_ok(),
                verb,
                "{segment}"
            );
        }
        assert!(has_field(&PLAIN_DESC, "phase"));
        assert!(!has_field(&PLAIN_DESC, "phases"));
        assert!(!has_field(&PATH_DESC, "phase"));
        assert!(!takes_path_at_first_level(&PLAIN_DESC));
        assert!(takes_path_at_first_level(&PATH_DESC));
        assert!(takes_path_at_first_level(&VARIANT_DESC));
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
