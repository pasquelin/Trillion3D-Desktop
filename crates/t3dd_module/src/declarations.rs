//! What a module declares at its step `declare` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` §3.7): its own
//! value, which the host merges into the registries in the order of the sort. What is
//! declared exists and reads even while the module is off.

use t3dd_alloc::MemoryAccount;
use t3dd_base::{CodeList, EngineError, ErrorCode, ModuleName};
use t3dd_command::CommandSet;
use t3dd_ecs::{ComponentSet, ResourceSet, SystemDecl};
use t3dd_frame::family::SystemFamily;
use t3dd_journal::JournalLevel;
use t3dd_settings::{DeclaredKey, SettingSetDecl};

use crate::codes;

/// A journal channel a module declares, with its level by default.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DeclaredChannel {
    /// The name of the channel, as `journal!` writes it.
    pub name: &'static str,
    /// Its level until `journal.level.<channel>` says otherwise, with the constant that names
    /// it: the origin of the default of its key.
    pub default_level: ChannelLevel,
}

/// The level a module gives one of its channels by default, from one constant: its value and
/// its path, taken from the same tokens (`channel_level!(YOUR_CHANNEL_LEVEL)`), so that the
/// default of the key `journal.level.<channel>` names the constant that gives it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChannelLevel {
    /// The level.
    pub level: JournalLevel,
    /// The path of the constant that gives it, as written.
    pub origin: &'static str,
}

/// The level a module gives a channel by default, from one constant
/// (`ModuleDeclarations::journal_channel(NAME, channel_level!(YOUR_CHANNEL_LEVEL))`).
#[macro_export]
macro_rules! channel_level {
    ($constant:path) => {
        $crate::ChannelLevel {
            level: $constant,
            origin: stringify!($constant),
        }
    };
}

/// A memory account a module declares: its name and the tag the allocator gave it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DeclaredAccount {
    /// The name of the account.
    pub name: &'static str,
    /// Its tag.
    pub account: MemoryAccount,
}

/// A set of keys a module declares: its name and its keys, in order.
#[derive(Clone, PartialEq, Debug)]
pub struct DeclaredKeys {
    /// The name of the set of keys, as a setting per key names it (`keys = "…"`).
    pub name: &'static str,
    /// Its keys, in order.
    pub keys: Vec<DeclaredKey>,
}

/// The declarations of one module: a private value, built by its `declare` and read by the
/// host only.
#[derive(Clone, Debug, Default)]
pub struct ModuleDeclarations {
    commands: Vec<&'static CommandSet>,
    settings: Vec<&'static SettingSetDecl>,
    components: Vec<&'static ComponentSet>,
    resources: Vec<&'static ResourceSet>,
    accounts: Vec<DeclaredAccount>,
    channels: Vec<DeclaredChannel>,
    systems: Vec<&'static SystemDecl>,
    families: Vec<SystemFamily>,
    facts: Vec<&'static str>,
    read_facts: Vec<&'static str>,
    stop_wait: Option<&'static str>,
    keyed_sets: Vec<DeclaredKeys>,
    codes: Vec<&'static ErrorCode>,
    code_lists: Vec<&'static CodeList>,
    capabilities: Vec<&'static str>,
    offered: Vec<&'static str>,
    taken: Vec<(&'static str, &'static str)>,
    taken_from_host: Vec<&'static str>,
    depots_posted: Vec<&'static str>,
    depots_taken: Vec<&'static str>,
}

impl ModuleDeclarations {
    /// Nothing declared.
    pub fn new() -> Self {
        Self::default()
    }

    /// The set of the module's commands and topics.
    pub fn commands(&mut self, set: &'static CommandSet) {
        self.commands.push(set);
    }

    /// A set of the module's settings.
    pub fn settings(&mut self, set: &'static SettingSetDecl) {
        self.settings.push(set);
    }

    /// The types of components the module declares: a set of its own name, another refused at the
    /// launch (`module.types_not_its_own`).
    pub fn components(&mut self, set: &'static ComponentSet) {
        self.components.push(set);
    }

    /// The resources and events the module declares, those its commands read among them: the
    /// facade declares their types at the launch, whether the module is on or not, before the
    /// types are frozen; its installation inserts the values (`StartOutput::resource`). A set of
    /// its own name, as `components`. Pure, like it: a declaration read at the launch, nothing per
    /// step.
    pub fn resources(&mut self, set: &'static ResourceSet) {
        self.resources.push(set);
    }

    /// A memory account the module counts its blocks under: the account already declared
    /// under that name when one is, so two calls give the same account.
    ///
    /// # Errors
    ///
    /// Every tag of the allocator is taken (`memory.accounts_full`).
    pub fn memory_account(&mut self, name: &'static str) -> Result<MemoryAccount, EngineError> {
        let account = t3dd_alloc::declare_account(name).map_err(|_| {
            EngineError::new(
                t3dd_alloc::codes::ACCOUNTS_FULL,
                t3dd_base::message!(
                    "every memory tag is taken: the account {name} was not declared",
                    name = name
                ),
            )
        })?;
        if !self.accounts.iter().any(|known| known.name == name) {
            self.accounts.push(DeclaredAccount { name, account });
        }
        Ok(account)
    }

    /// A journal channel of the module, with its level by default and the constant that names
    /// it (`channel_level!`). Its name is the key of its level (`journal.level.<name>`): one that is
    /// no name of a key is refused at the launch (`module.channel_name_refused`).
    pub fn journal_channel(&mut self, name: &'static str, default_level: ChannelLevel) {
        self.channels.push(DeclaredChannel {
            name,
            default_level,
        });
    }

    /// A system the module adds to the graphs of the steps, in the order of its declaration:
    /// a node of the graph of the steps, planned at each step, while the module is on. A part
    /// that serves only on some machines or under some settings goes in another module, which
    /// requires this one and which the project switches on or not: what does not serve is in no
    /// graph.
    pub fn system(&mut self, decl: &'static SystemDecl) {
        self.systems.push(decl);
    }

    /// A family of the module's systems, with its cadence and its budget by default.
    pub fn family(&mut self, family: SystemFamily) {
        self.families.push(family);
    }

    /// A fact the module gives, or a family of facts (`prefix.*`): each listed in the facts the
    /// engine knows with this module as provider. It publishes them through its `FactOutbox`.
    pub fn fact(&mut self, name: &'static str) {
        self.facts.push(name);
    }

    /// A fact, or a family of facts (`prefix.*`), the module wants to be told of while it runs
    /// (`RunningModule::facts_changed`).
    pub fn reads_fact(&mut self, name: &'static str) {
        self.read_facts.push(name);
    }

    /// One of its settings, in milliseconds: how long its threads may take to end after its
    /// stop. A thread still running past that value — the one in force for the life that
    /// stops — plus `module.thread_stop_grace_ms` is reported once; without it, the margin
    /// alone. A second call keeps the last.
    pub fn stop_wait(&mut self, setting: &'static str) {
        self.stop_wait = Some(setting);
    }

    /// The keys of one of its sets of keys, in order: the host hands them to the registry of
    /// the settings before its freeze. Two modules never declare the same set of keys.
    pub fn setting_keys(&mut self, keys: &'static str, list: Vec<DeclaredKey>) {
        self.keyed_sets.push(DeclaredKeys {
            name: keys,
            keys: list,
        });
    }

    /// Its error codes, with their descriptions: a list its crate writes by
    /// `t3dd_base::error_codes!` (`codes::LIST`), which `error.list` reads. A module may give
    /// several. A code declared by two modules is refused, both named; a code the module
    /// declares twice, in one list or in two, is refused too.
    pub fn error_codes(&mut self, list: &'static CodeList) {
        self.codes.extend_from_slice(list.codes);
        self.code_lists.push(list);
    }

    /// A capability of the host the module gives once installed, one of `Capabilities::WORDS`
    /// (`gpu`): the host announces it while the module runs, unless its installation withholds
    /// it for that life (`StartOutput::withhold_capability`). A name that is none of them is
    /// refused at the launch (`module.capability_unknown`).
    pub fn capability(&mut self, name: &'static str) {
        self.capabilities.push(name);
    }

    /// A value its preparation offers to a module that requires it (`PrepareContext::offer`).
    /// Declared once: a name declared twice is refused at the launch (`module.declared_twice`).
    pub fn offers(&mut self, name: &'static str) {
        self.offered.push(name);
    }

    /// The offer `name` of the module `from`, which it requires, that its preparation takes
    /// (`PrepareContext::take_offer`). One taker per offer.
    pub fn takes(&mut self, from: &'static str, name: &'static str) {
        self.taken.push((from, name));
    }

    /// The value `name` the program of the host offers at its launch
    /// (`EngineBuilder::host_offer`), that its preparation takes
    /// (`PrepareContext::take_host_offer`).
    pub fn takes_from_host(&mut self, name: &'static str) {
        self.taken_from_host.push(name);
    }

    /// The depot of loading `name` it posts values in (`ModuleOpener::loading_depot`,
    /// `007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` point 3): several modules may post in one depot.
    pub fn loading_depot_posts(&mut self, name: &'static str) {
        self.depots_posted.push(name);
    }

    /// The depot of loading `name` it takes values from (`ModuleOpener::loading_depot_intake`):
    /// one taker per depot, two refused at the launch (`module.declared_twice`).
    pub fn loading_depot_takes(&mut self, name: &'static str) {
        self.depots_taken.push(name);
    }

    /// The sets of commands, in the order declared.
    pub fn command_sets(&self) -> &[&'static CommandSet] {
        &self.commands
    }

    /// The sets of settings, in the order declared.
    pub fn setting_sets(&self) -> &[&'static SettingSetDecl] {
        &self.settings
    }

    /// The sets of components, in the order declared.
    pub fn component_sets(&self) -> &[&'static ComponentSet] {
        &self.components
    }

    /// The sets of resources and events, in the order declared: what the facade declares to
    /// the registry of the types.
    pub fn resource_sets(&self) -> &[&'static ResourceSet] {
        &self.resources
    }

    /// The memory accounts, in the order declared.
    pub fn accounts(&self) -> &[DeclaredAccount] {
        &self.accounts
    }

    /// The journal channels, in the order declared.
    pub fn channels(&self) -> &[DeclaredChannel] {
        &self.channels
    }

    /// Adds to `into` its journal channels as the journal takes them, each of `module` at the
    /// level it declares by default: what a host freezes, and the default it gives the key of
    /// the channel in `journal.level.*`. The one writing of that turn, for the facade and for
    /// the editor.
    pub fn journal_channels_of(
        &self,
        module: ModuleName,
        into: &mut Vec<t3dd_journal::ChannelDeclaration>,
    ) {
        into.extend(
            self.channels
                .iter()
                .map(|channel| t3dd_journal::ChannelDeclaration {
                    name: channel.name,
                    module,
                    level: channel.default_level.level,
                    origin: Some(channel.default_level.origin),
                }),
        );
    }

    /// Adds to `into` the keys of `frame.family.*.budget_permille` its families give, each with
    /// the budget it declares by default: the one writing of those keys, for the host of the
    /// modules and for the editor.
    pub fn family_budget_keys(&self, into: &mut Vec<DeclaredKey>) {
        into.extend(
            self.families.iter().map(|family| {
                DeclaredKey::with_default(family.name, family.default_budget.clone())
            }),
        );
    }

    /// The systems, in the order declared.
    pub fn systems(&self) -> &[&'static SystemDecl] {
        &self.systems
    }

    /// The families of systems, in the order declared.
    pub fn families(&self) -> &[SystemFamily] {
        &self.families
    }

    /// The facts and families of facts it gives, in the order declared.
    pub fn facts(&self) -> &[&'static str] {
        &self.facts
    }

    /// The facts and families of facts it reads, in the order declared.
    pub fn read_facts(&self) -> &[&'static str] {
        &self.read_facts
    }

    /// The offers it makes, in the order declared.
    pub fn offered(&self) -> &[&'static str] {
        &self.offered
    }

    /// The offers it takes, by the module that makes each and its name, in the order declared.
    pub fn taken(&self) -> &[(&'static str, &'static str)] {
        &self.taken
    }

    /// The values of the host it takes, in the order declared.
    pub fn taken_from_host(&self) -> &[&'static str] {
        &self.taken_from_host
    }

    /// The depots of loading it posts in, in the order declared.
    pub(crate) fn depots_posted(&self) -> &[&'static str] {
        &self.depots_posted
    }

    /// The depots of loading it takes from, in the order declared.
    pub(crate) fn depots_taken(&self) -> &[&'static str] {
        &self.depots_taken
    }

    /// The capabilities it gives once installed, in the order declared.
    pub fn capabilities(&self) -> &[&'static str] {
        &self.capabilities
    }

    /// Its sets of keys, in the order declared.
    pub fn keyed_sets(&self) -> &[DeclaredKeys] {
        &self.keyed_sets
    }

    /// Its error codes, list after list, in the order declared.
    pub fn codes(&self) -> &[&'static ErrorCode] {
        &self.codes
    }

    /// Its lists of error codes, with their descriptions, in the order declared.
    pub fn code_lists(&self) -> &[&'static CodeList] {
        &self.code_lists
    }

    /// The setting its threads' time to end is read from, when it named one.
    pub fn stop_wait_setting(&self) -> Option<&'static str> {
        self.stop_wait
    }

    /// Whether `other` declares the same things, in the same order: the same sets (the same
    /// statics), accounts, channels, systems, families and facts given and read. What a
    /// replayed `declare` must give.
    pub fn same_as(&self, other: &Self) -> bool {
        same_statics(&self.commands, &other.commands)
            && same_statics(&self.settings, &other.settings)
            && same_statics(&self.components, &other.components)
            && same_statics(&self.resources, &other.resources)
            && self.accounts == other.accounts
            && self.channels == other.channels
            && same_statics(&self.systems, &other.systems)
            && self.facts == other.facts
            && self.read_facts == other.read_facts
            && self.stop_wait == other.stop_wait
            && self.keyed_sets == other.keyed_sets
            && self.capabilities == other.capabilities
            && self.offered == other.offered
            && self.taken == other.taken
            && self.taken_from_host == other.taken_from_host
            && self.depots_posted == other.depots_posted
            && self.depots_taken == other.depots_taken
            // The codes are those of the lists, list after list: the lists compared say both.
            && same_statics(&self.code_lists, &other.code_lists)
            && self.families.len() == other.families.len()
            && self
                .families
                .iter()
                .zip(&other.families)
                .all(|(one, two)| same_family(one, two))
    }
}

/// Whether two lists name the same statics, in the same order.
fn same_statics<T>(one: &[&'static T], two: &[&'static T]) -> bool {
    one.len() == two.len()
        && one
            .iter()
            .zip(two)
            .all(|(one, two)| core::ptr::eq(*one, *two))
}

/// Whether two families are declared alike.
fn same_family(one: &SystemFamily, two: &SystemFamily) -> bool {
    one.name == two.name
        && one.cadence == two.cadence
        && one.default_budget == two.default_budget
        && match (&one.passes, &two.passes) {
            (None, None) => true,
            (Some(one), Some(two)) => core::ptr::eq(one.set, two.set),
            _ => false,
        }
}

/// The error of a name two modules declare: both named.
pub(crate) fn declared_twice(
    what: &str,
    name: &str,
    first: ModuleName,
    second: ModuleName,
) -> EngineError {
    EngineError::new(
        codes::DECLARED_TWICE,
        t3dd_base::message!(
            "the {what} {name} is declared by the module {first} and by the module {second}",
            what = what,
            name = name,
            first = first.0,
            second = second.0;
            hint = "give the {what} of each module a name of its own"
        ),
    )
}

/// The error of a name one module declares twice: the module named.
pub(crate) fn declared_twice_by(what: &str, name: &str, module: ModuleName) -> EngineError {
    EngineError::new(
        codes::DECLARED_TWICE,
        t3dd_base::message!(
            "the {what} {name} is declared twice by the module {module}",
            what = what,
            name = name,
            module = module.0;
            hint = "declare each {what} of the module once"
        ),
    )
}

#[cfg(test)]
mod tests {
    use t3dd_base::EngineError;

    use super::{DeclaredAccount, ModuleDeclarations};

    /// Two declarations of the same account give the same tag, and the account is declared
    /// once: a replayed `declare` and a module that names its account twice agree.
    #[test]
    fn memory_account_twice_gives_the_same() -> Result<(), EngineError> {
        let mut declared = ModuleDeclarations::new();
        let first = declared.memory_account("test.module.account")?;
        let again = declared.memory_account("test.module.account")?;
        assert_eq!(first, again);
        assert_eq!(
            declared.accounts(),
            [DeclaredAccount {
                name: "test.module.account",
                account: first,
            }]
        );
        let mut replayed = ModuleDeclarations::new();
        assert_eq!(replayed.memory_account("test.module.account")?, first);
        Ok(())
    }

    /// Two declarations of the same codes by two lists — the same texts, other descriptions —
    /// are not the same: what `error.list` says of them differs.
    #[test]
    fn the_lists_of_the_codes_tell_two_declarations_apart() {
        static CODE: t3dd_base::ErrorCode = t3dd_base::ErrorCode::declare("test.listed");
        static CODES: [&t3dd_base::ErrorCode; 1] = [&CODE];
        static ONE: t3dd_base::CodeList = t3dd_base::CodeList {
            codes: &CODES,
            about: &[" One description."],
        };
        static OTHER: t3dd_base::CodeList = t3dd_base::CodeList {
            codes: &CODES,
            about: &[" Another description."],
        };
        let declared = |list: &'static t3dd_base::CodeList| {
            let mut declared = ModuleDeclarations::new();
            declared.error_codes(list);
            declared
        };
        assert!(declared(&ONE).same_as(&declared(&ONE)));
        assert!(!declared(&ONE).same_as(&declared(&OTHER)));
    }
}
