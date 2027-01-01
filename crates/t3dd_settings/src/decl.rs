//! What a declaration of settings is: static data, written by the derivation `Settings` (or
//! by hand, which is worth as much), read by the registry at its freeze and never built by
//! reflection at run time (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/165-reglages-architecture.md` §3.3, §4).

use core::fmt;

use t3dd_base::{HostKind, HostProfile};
use t3dd_collections::BitSet;
use t3dd_reflect::Reflect;

use crate::fact::FactView;
use crate::value::{KindMismatch, SettingValue};

/// The rank of a setting among the settings of its set (`SettingSetDecl::settings`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct FieldIndex(pub u16);

impl FieldIndex {
    /// The rank, to index a slice.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Where a value of a setting comes from, from the weakest to the strongest. The order is a
/// constant: changing it would change the meaning of every file written (EX-22).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Source {
    /// The default of the declaration, in the code.
    Declared,
    /// The file of the person for all the projects on this computer (shown « Global »), kept
    /// outside every project, read by a host of development only (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
    /// `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`).
    AllProjects,
    /// `settings/project.toml` of the project.
    Project,
    /// The platform files whose conditions hold, in the order the project writes.
    Platform,
    /// The root document of the scene of a world: `scope = track` only.
    Scene,
    /// The file of the user, or of one user profile.
    User,
    /// The command line, the commands, the interface: in memory.
    Session,
}

t3dd_base::define_choice_table!(Source {
    Declared,
    AllProjects,
    Project,
    Platform,
    Scene,
    User,
    Session
} read byte);

impl Source {
    /// The name of the source, in messages and in the provenance.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Declared => "default",
            Self::AllProjects => "all_projects",
            Self::Project => "project",
            Self::Platform => "platform",
            Self::Scene => "scene",
            Self::User => "user",
            Self::Session => "session",
        }
    }

    /// Whether a host of `profile` has this source: the file for all the projects is read by a
    /// host of development alone (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 5); every other
    /// source, by any host. The one place of that rule: the start, the freeze, the swap and the
    /// commands ask it here.
    pub const fn read_by(self, profile: HostProfile) -> bool {
        !matches!(self, Self::AllProjects) || matches!(profile, HostProfile::Development)
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

t3dd_base::define_flags! {
    /// The sources where a setting admits a value, besides its default.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct SourceSet(u8) of Source;
}

impl SourceSet {
    /// The sources of the set a file or a command writes: the default taken out.
    #[must_use]
    pub const fn writable(self) -> Self {
        self.without(Source::Declared)
    }

    /// Whether the set holds a source other than the default: otherwise the setting is a
    /// constant, not a setting.
    pub const fn has_writable_source(self) -> bool {
        !self.writable().is_empty()
    }
}

impl fmt::Display for SourceSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for source in self.members() {
            if !first {
                f.write_str(", ")?;
            }
            f.write_str(source.as_str())?;
            first = false;
        }
        Ok(())
    }
}

/// Who may change a setting in a shipped game.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Writer {
    /// Only the author: project, platform, scene, and the session of a development host.
    Author,
    /// The player too, through the user and session sources.
    Player,
}

/// What one value of a setting is for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Scope {
    /// One value for the whole host.
    Global,
    /// One value per world (a track of the frame loop); the only scope with a scene source.
    Track,
    /// One value per output stage.
    Output,
    /// One value per user profile.
    User,
}

impl Scope {
    /// The name of the scope.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Track => "track",
            Self::Output => "output",
            Self::User => "user",
        }
    }
}

/// What a value waits for before the consumer applies it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReloadTarget {
    /// A named resource that is remade (a pool, the clock of a track).
    Resource(&'static str),
    /// The scene of the world.
    Scene,
    /// The module: stopped then started.
    Module,
    /// The host: the process.
    Host,
}

impl ReloadTarget {
    /// How late the target reloads, from the soonest: a value derived from a setting that
    /// waits takes the later of its own moment and that of what it reads. Only the order of
    /// two latenesses means something.
    pub const fn lateness(self) -> u8 {
        /// The targets, from the soonest to reload: the rank of each is its lateness.
        enum Rank {
            Resource,
            Scene,
            Module,
            Host,
        }
        (match self {
            Self::Resource(_) => Rank::Resource,
            Self::Scene => Rank::Scene,
            Self::Module => Rank::Module,
            Self::Host => Rank::Host,
        }) as u8
    }
}

/// When a new value takes effect: the three moments of rule n°4, not one more.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TakesEffect {
    /// At step 1c of the next step of each world.
    NextBoundary,
    /// At the next load of the target.
    Reload {
        /// What reloads.
        target: ReloadTarget,
        /// Why the value cannot be applied sooner.
        reason: &'static str,
    },
    /// At the next build: written by the configuration of the build, never at run time.
    Build {
        /// Why the value is fixed by the build.
        reason: &'static str,
    },
}

/// Whether the default depends on the machine (DEC-105).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MachineRule {
    /// `machine = none`: the author declares that the right value does not depend on the
    /// machine.
    None,
    /// Nothing said: admitted only with a derived default, which is a rule on the machine.
    Unstated,
}

/// Where the default comes from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DefaultOrigin {
    /// `measure: <bench and result file>`.
    Measure(&'static str),
    /// `trillion3d: <document, section>`: a hint, never a value that comes from elsewhere.
    Trillion3d(&'static str),
    /// `standard: <standard or interface>`.
    Standard(&'static str),
    /// `fact: <fact>`.
    Fact(&'static str),
    /// `reasoning: <sentence>`.
    Reasoning(&'static str),
    /// `to_measure: <bench>`.
    ToMeasure(&'static str),
}

/// The group of render levels a setting belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GroupName {
    /// `group = none`: no level touches it.
    None,
    /// The group of this name.
    Named(&'static str),
}

/// In which outputs of a build a setting exists (DEC-144).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OnlyIn {
    /// Every output.
    All,
    /// The development outputs only: absent from a shipped game.
    Development,
    /// The test outputs only: absent from a shipped game.
    Test,
}

/// What a selector chooses (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/165-reglages-architecture.md` §3.5). Choosing a profile is writing
/// its selector: it has sources, a provenance and bounds, like any setting.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Selects {
    /// One profile among those of a group: the value is the name of the profile, and its
    /// profiles set only settings of this group.
    Group(&'static str),
    /// A free profile of this name, on or off: the value is a boolean. Two free profiles that
    /// set the same setting say which comes after the other.
    Free(&'static str),
}

/// A setting on its way out.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Deprecation {
    /// The setting that replaces it.
    pub replaced_by: &'static str,
    /// The version from which it is removed.
    pub removed_in: &'static str,
}

/// How a default is made. The fixed value and the value by host are those of the `Default`
/// the derivation writes for the set: the default is written once, in the code.
#[derive(Clone, Copy, Debug)]
pub enum DefaultRule {
    /// The value of the field in the default of the set.
    Fixed,
    /// The value of the field in the default of the set made for the profile of the host
    /// (`development = …, shipped = …`).
    ByHost,
    /// The setting is fixed by the build: the set holds the value compiled in, and the default
    /// the build takes when it says nothing is kept beside it.
    Built {
        /// The default of the declaration.
        declared: fn() -> SettingValue,
    },
    /// A pure rule on the facts of the machine and on other settings, which says what it
    /// reads. Total: it gives a value for any set of facts, a fact absent included.
    Derived {
        /// The rule.
        rule: fn(&FactView<'_>) -> SettingValue,
        /// The facts and settings it reads; `gpu.*` reads every fact under `gpu`.
        reads: &'static [&'static str],
    },
}

impl DefaultRule {
    /// Whether the default is a rule.
    pub const fn is_derived(&self) -> bool {
        matches!(self, Self::Derived { .. })
    }
}

/// One setting of a set.
#[derive(Clone, Copy, Debug)]
pub struct SettingDecl {
    /// The full name, `domain.path`: the grammar of the commands, 64 bytes at most.
    pub name: &'static str,
    /// The ranks of the reflection from the set down to the field: one rank, a field of the set (a
    /// structure nested in a set is refused,
    /// `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    /// point 45 (a)).
    pub path: &'static [u32],
    /// How the default is made.
    pub default: DefaultRule,
    /// Whether the default depends on the machine (DEC-105).
    pub machine: MachineRule,
    /// Where the default comes from.
    pub origin: DefaultOrigin,
    /// The sources that may give it a value.
    pub sources: SourceSet,
    /// Who may change it in a shipped game.
    pub writer: Writer,
    /// One value for what.
    pub scope: Scope,
    /// The value changes the result of the simulation: per world (`scope = track`),
    /// replayed from the record, imposed on a world that does not decide (DEC-136).
    pub simulation: bool,
    /// The setting grants scopes, lifts a confirmation, decides which files or facts the
    /// values of such settings come from, chooses a program the engine runs or a file it
    /// writes out of the sight of the gate: a command writes it only with the scope `admin`
    /// of its caller, or once a person confirms it at the moment (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/165-reglages-architecture.md`
    /// §3.3, §3.8). Global, in no group.
    pub admin: bool,
    /// When a new value takes effect.
    pub takes_effect: TakesEffect,
    /// Its group of render levels; `None` takes the group of the set.
    pub group: Option<GroupName>,
    /// When the setting is a selector: what it chooses.
    pub selects: Option<Selects>,
    /// For a setting per key (a field `KeyedSetting<T>`): the name of the set of keys, known
    /// at the freeze (`journal_channels`). Its name then holds one segment `*`, which each
    /// key replaces (`journal.level.*` gives `journal.level.<channel>`).
    pub keys: Option<&'static str>,
    /// What a change makes the consumers redo (`pipelines`, `gpu_memory`…).
    pub rebuilds: &'static [&'static str],
    /// The version that brought it.
    pub since: Option<&'static str>,
    /// Its former names, read in the files and resolved to this one.
    pub renamed_from: &'static [&'static str],
    /// Whether it is on its way out.
    pub deprecated: Option<Deprecation>,
    /// In which outputs it exists.
    pub only_in: OnlyIn,
}

/// The least and the greatest bound of a `range(a..=b)` or a `length(a..=b)`, as its
/// declaration writes them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BoundTexts {
    /// The least bound.
    pub least: &'static str,
    /// The greatest bound.
    pub greatest: &'static str,
}

/// What the declaration of one setting writes, as text: the expressions of its default and of
/// its bounds, so that a check reads which constant a declaration names
/// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// points 15 and 16). The derivation writes them, in the order of `SettingSetDecl::settings`, one
/// space between two words (a name or a literal) and none elsewhere: `t3dd_journal::RING_RECORDS`,
/// `Some(2)`, `1.0/8.0`, `MOST as u32`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SettingTexts {
    /// The expressions of the default: one for a value, the value of a host of development
    /// then that of a shipped game for a default by host; a derived default gives none, its
    /// rule being no expression of a value.
    pub default: &'static [&'static str],
    /// The bounds of its `range(…)`, when it has one.
    pub range: Option<BoundTexts>,
    /// The bounds of its `length(…)`, when it has one.
    pub length: Option<BoundTexts>,
}

/// The limit a fact of the machine gives to a setting of a set: the declaration names the fact
/// (`#[setting(…, fact_limit(max = "memory.allowed_bytes"))]`), and the registry narrows the
/// declared bounds by its value, as a platform file does by `[limits]`. One side at least.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FactLimit {
    /// The setting in the set.
    pub field: FieldIndex,
    /// The fact the value never goes under.
    pub min: Option<&'static str>,
    /// The fact the value never goes past.
    pub max: Option<&'static str>,
}

/// What the default of a set is made for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DefaultContext {
    /// The kind of the host.
    pub host: HostKind,
    /// The profile of the host: the defaults `by_host` read it.
    pub profile: HostProfile,
}

/// A combination of values that the check of a set refuses (REG-6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CombinationError {
    /// The settings in cause, by their full names.
    pub settings: &'static [&'static str],
    /// Why the combination is refused.
    pub reason: &'static str,
}

impl CombinationError {
    /// The check of a set whose whole number at `low` stays at or under its whole number at
    /// `high`: `refused` when it is above; accepted when either field holds no whole number.
    pub fn unless_at_most(
        set: &dyn SettingSetValue,
        (low, high): (FieldIndex, FieldIndex),
        refused: Self,
    ) -> Result<(), Self> {
        match (set.read(low).as_unsigned(), set.read(high).as_unsigned()) {
            (Some(low), Some(high)) if low > high => Err(refused),
            _ => Ok(()),
        }
    }
}

impl fmt::Display for CombinationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.reason, self.settings.join(", "))
    }
}

/// A set of settings: one structure, which is what the systems read.
#[derive(Clone, Copy, Debug)]
pub struct SettingSetDecl {
    /// The domain of its settings: its module, or a domain of the foundation.
    pub domain: &'static str,
    /// The stable name of the structure in the reflection.
    pub type_name: &'static str,
    /// The group of render levels of its settings, unless a setting says otherwise.
    pub group: GroupName,
    /// Its settings, in the order of their `FieldIndex`.
    pub settings: &'static [SettingDecl],
    /// The default of the set, for the profile of the host.
    pub new_default: fn(&DefaultContext) -> Box<dyn SettingSetValue>,
    /// A pure check of a combination of fields, on the set as it would be after a write.
    pub check: Option<SetCheck>,
    /// Which field of the set outweighs the value of another: a floor that lifts it, a ceiling
    /// that lowers it (REG-14, `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
    pub outweighs: Option<SetOutweighs>,
}

/// The check of a combination of the fields of a set (REG-6).
pub type SetCheck = fn(&dyn SettingSetValue) -> Result<(), CombinationError>;

/// The field of a set whose value outweighs the value of `field` in the set as it is — a floor
/// that lifts it, a ceiling that lowers it —; `None` when the value of `field` is the one that
/// acts. Pure, like a [`SetCheck`]: the rule stays written once, by the consumer that applies
/// it (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
pub type SetOutweighs = fn(&dyn SettingSetValue, FieldIndex) -> Option<FieldIndex>;

/// Whether a rule [`SetOutweighs`] of `set` may say that `by` outweighs `field`: two settings of
/// the set, of one scope, neither per key — the value of one then stands beside the value of the
/// other in every world, output or profile (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
pub(crate) fn outweighs_admitted(set: &SettingSetDecl, field: FieldIndex, by: FieldIndex) -> bool {
    match (
        set.settings.get(field.index()),
        set.settings.get(by.index()),
    ) {
        (Some(field), Some(by)) => {
            field.scope == by.scope && field.keys.is_none() && by.keys.is_none()
        }
        _ => false,
    }
}

impl SettingSetDecl {
    /// The address of this static declaration: what tells two sets apart, a set being
    /// declared once, by one `static`. The only writing of that rule, which every table that
    /// keeps or finds a set by an integer key uses (the registry, the published copies, the
    /// copies of a world): two such tables always meet on the same key. Comparing two
    /// references at once stays `core::ptr::eq`, which keeps nothing.
    #[inline]
    pub fn address(&'static self) -> usize {
        core::ptr::from_ref(self).addr()
    }

    /// The group of the setting at `field`.
    pub fn group_of(&self, field: FieldIndex) -> GroupName {
        self.settings
            .get(field.index())
            .and_then(|setting| setting.group)
            .unwrap_or(self.group)
    }
}

/// A set of settings as a value: what the derivation implements. Its fields are read and
/// written by rank, through a `match`, never by name.
pub trait SettingSetValue: Reflect {
    /// The declaration of the set.
    fn decl(&self) -> &'static SettingSetDecl;
    /// What the declaration writes for each setting, as text, in the order of its settings;
    /// none for a set declared by hand, which writes no expression.
    fn texts(&self) -> &'static [SettingTexts] {
        &[]
    }
    /// The settings a fact of the machine limits, in their order; none for a set that declares
    /// no such limit.
    fn fact_limits(&self) -> &'static [FactLimit] {
        &[]
    }
    /// The value of the setting at `field`, owned: a text or a list is copied. A check of a
    /// set that reads a text or a list reads it in place, by `t3dd_reflect::value_as` on its
    /// set, never by this copy, which a check of a set would make and free at each judgment.
    fn read(&self, field: FieldIndex) -> SettingValue;
    /// Writes `value` into the setting at `field`; never converts. Refused, the field is left
    /// as it was.
    fn write(&mut self, field: FieldIndex, value: &SettingValue) -> Result<(), KindMismatch>;
    /// Moves `value` into the setting at `field` and leaves its former value in `value`:
    /// without allocation for a scalar or a text.
    fn swap(&mut self, field: FieldIndex, value: &mut SettingValue) -> Result<(), KindMismatch>;
    /// A copy of the set, boxed: a published copy for a world.
    fn clone_set(&self) -> Box<dyn SettingSetValue>;
    /// The value of the key of rank `key` of the setting per key at `field`. A set without
    /// such a setting reads nothing.
    fn read_keyed(&self, _field: FieldIndex, _key: usize) -> SettingValue {
        SettingValue::Empty
    }
    /// Writes the key of rank `key` of the setting per key at `field`; never converts. A set
    /// without such a setting refuses.
    fn write_keyed(
        &mut self,
        _field: FieldIndex,
        _key: usize,
        _value: &SettingValue,
    ) -> Result<(), KindMismatch> {
        Err(KindMismatch)
    }
}

/// A setting, designated without its name in text: the derivation writes one constant per
/// field (`ShadowSettings::ATLAS_SIZE`).
#[derive(Clone, Copy, Debug)]
pub struct SettingRef {
    /// The set.
    pub set: &'static SettingSetDecl,
    /// The setting in the set.
    pub field: FieldIndex,
}

impl SettingRef {
    /// The declaration of the setting.
    pub fn decl(&self) -> Option<&'static SettingDecl> {
        self.set.settings.get(self.field.index())
    }

    /// The name of the setting, as a refusal or a message cites it; the domain of its set for a
    /// field the set does not declare.
    pub fn name(&self) -> &'static str {
        self.decl().map_or(self.set.domain, |decl| decl.name)
    }
}

/// The fields of one set that changed: one bit per field, made once at the size of the set
/// and cleared at the next step 1c.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FieldBits {
    bits: BitSet,
}

impl FieldBits {
    /// The bits of a set of `count` fields, all clear.
    pub fn for_fields(count: usize) -> Self {
        Self {
            bits: BitSet::with_capacity(count),
        }
    }

    /// The bits of a set of `count` fields, all set: a start is a change of every field.
    pub fn all(count: usize) -> Self {
        let mut bits = Self::for_fields(count);
        for field in 0..count {
            bits.bits.insert(field);
        }
        bits
    }

    /// Marks `field` changed; a field past the size of the set is not marked, so the bits
    /// never grow after they are made.
    pub fn mark(&mut self, field: FieldIndex) {
        if field.index() < self.bits.capacity() {
            self.bits.insert(field.index());
        }
    }

    /// Sets or clears the bit of `field`; a field past the size of the set is left out.
    pub(crate) fn put(&mut self, field: FieldIndex, on: bool) {
        if on {
            self.mark(field);
        } else {
            self.bits.remove(field.index());
        }
    }

    /// Whether `field` changed.
    pub fn contains(&self, field: FieldIndex) -> bool {
        self.bits.contains(field.index())
    }

    /// Whether no field changed.
    pub fn is_clear(&self) -> bool {
        self.bits.is_empty()
    }

    /// Clears every bit.
    pub fn clear(&mut self) {
        self.bits.clear();
    }

    /// The fields that changed, in order.
    pub fn iter(&self) -> impl Iterator<Item = FieldIndex> + '_ {
        self.bits
            .iter()
            .filter_map(|at| u16::try_from(at).ok())
            .map(FieldIndex)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_reflect::Reflect;

    use super::*;
    use crate::Settings;

    /// A set of one field.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "address.first", version = 1, default)]
    #[settings(domain = "address", group = none)]
    struct FirstSettings {
        /// A count.
        #[reflect(range(0..=100), unit = "count(items)")]
        #[setting(default = 1, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = author)]
        count: u32,
    }

    /// A second set of one field.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "address.second", version = 1, default)]
    #[settings(domain = "address", group = none)]
    struct SecondSettings {
        /// A size.
        #[reflect(range(0..=100), unit = "count(items)")]
        #[setting(default = 2, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = author)]
        size: u32,
    }

    #[test]
    fn a_set_is_told_apart_by_the_address_of_its_declaration() {
        // The same declaration, reached by its type and by a value of the set, gives the
        // same address, which is where the declaration lives; two declarations give two.
        let first = FirstSettings::DECL.address();
        let through_a_value = FirstSettings { count: 3 }.decl().address();
        assert_eq!(first, through_a_value);
        assert_eq!(first, core::ptr::from_ref(FirstSettings::DECL).addr());
        assert_ne!(first, SecondSettings::DECL.address());
    }

    #[test]
    fn sources_are_ordered_and_named() {
        assert!(Source::Session > Source::User && Source::User > Source::Scene);
        assert!(Source::Platform > Source::Project && Source::Project > Source::Declared);
        let set = SourceSet::of(&[Source::Project, Source::Session]);
        assert!(set.contains(Source::Project) && !set.contains(Source::User));
        assert!(set.has_writable_source());
        assert!(!SourceSet::of(&[Source::Declared]).has_writable_source());
        assert_eq!(set.to_string(), "project, session");
    }

    #[test]
    fn field_bits_mark_and_list() {
        let mut bits = FieldBits::for_fields(130);
        assert!(bits.is_clear());
        bits.mark(FieldIndex(0));
        bits.mark(FieldIndex(129));
        bits.mark(FieldIndex(500));
        assert!(bits.contains(FieldIndex(129)) && !bits.contains(FieldIndex(1)));
        assert_eq!(
            bits.iter().collect::<Vec<_>>(),
            [FieldIndex(0), FieldIndex(129)]
        );
        bits.clear();
        assert!(bits.is_clear());
        assert_eq!(FieldBits::all(3).iter().count(), 3);
    }
}
