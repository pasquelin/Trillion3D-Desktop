//! The settings `shader.*` of the lot `shader-L1` (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/006-surface-de-commande.md` §9):
//! each declared once with its default, its bounds, its sources and when it takes effect. Those of
//! the reading (a) of question 1 (`shader.ahead.*`, `shader.release.after_unload_ms`) are not
//! declared while the question is open (§9).

use t3dd_base::{HostKind, HostProfile};
use t3dd_reflect::Reflect;
use t3dd_settings::{FactSet, FactValue, Settings, fact_names};

use crate::order::PrepareOrder;
use crate::system::{AfterLoadPolicy, ShaderConfig};
use crate::variants::UnforeseenFallback;

macro_rules! choice {
    ($(#[$meta:meta])* $name:ident, $reflect:literal { $($(#[$vmeta:meta])* $variant:ident),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(
            Clone, Copy, PartialEq, Eq, Hash, Debug, Default,
            t3dd_settings::SettingChoice, t3dd_reflect::Reflect,
        )]
        #[reflect(name = $reflect)]
        pub(crate) enum $name {
            $($(#[$vmeta])* $variant,)+
        }
    };
}

choice! {
    /// `shader.after_load.creations`: what may be created after the loading (§3.8).
    CreationsChoice, "shader.creations_choice" {
        /// Nothing: C-3 as promised.
        #[default]
        None,
    }
}

choice! {
    /// `shader.after_load.policy`: what a creation asked after the loading does (§3.9).
    PolicyChoice, "shader.policy_choice" {
        /// Nothing is created: the unforeseen case falls back.
        #[default]
        Never,
        /// Linked from pieces (blocked until the pieces by API exist: as `never`).
        FastLink,
        /// Created in the background.
        Background,
        /// Waited for, for an output whose clock is not real time only.
        WaitOffline,
    }
}

choice! {
    /// `shader.unforeseen.fallback`: what an unforeseen case is drawn with (§3.9).
    FallbackChoice, "shader.fallback_choice" {
        /// The variant with branches, then the neutral matter.
        #[default]
        Branching,
        /// The neutral matter of its slot.
        Neutral,
        /// Nothing: the pass is skipped with its group.
        Skip,
    }
}

choice! {
    /// `shader.prepare.order`: the order of the creations of the gate (§3.8).
    OrderChoice, "shader.order_choice" {
        /// The longest first, the programs of the engine at the head.
        #[default]
        LongestFirst,
        /// The first used first.
        FirstUse,
        /// As declared.
        Declared,
    }
}

choice! {
    /// `shader.package.keep_bytes`: whether the bytes of the artifacts stay after the gate (§3.10).
    KeepBytesChoice, "shader.keep_bytes_choice" {
        /// Kept: something may still create.
        #[default]
        Keep,
        /// Given back once the gate is open.
        ReleaseAfterLoad,
    }
}

choice! {
    /// `shader.pieces.mode`: whole pipelines or linked pieces (§3.9).
    PiecesChoice, "shader.pieces_choice" {
        /// The capacity read, and the bench says whether pieces win.
        #[default]
        Auto,
        /// Whole pipelines.
        Whole,
        /// Linked pieces.
        Pieces,
    }
}

choice! {
    /// `shader.reload.vulkan_shader_objects`: the objects of shaders of Vulkan on reloading.
    ShaderObjectsChoice, "shader.shader_objects_choice" {
        /// On where the extension is read.
        #[default]
        Auto,
        /// On.
        On,
        /// Off.
        Off,
    }
}

/// The settings `shader.after_load.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader.after_load_settings", version = 1, default)]
#[settings(domain = "shader.after_load", group = none)]
pub(crate) struct ShaderAfterLoadSettings {
    /// What may be created after the loading. Not read yet: `none` is its one value.
    #[setting(default = CreationsChoice::None, machine = none,
              origin = "reasoning: (§3.8): C-3 as it is promised; nothing else is declared while question 1 is open",
              sources = "project, platform", writer = author,
              takes_effect = reload(module, reason = "taken at the next loading"))]
    pub creations: CreationsChoice,

    /// What a creation asked after the loading does; `wait_offline` is refused under a clock of
    /// real time.
    #[setting(default = PolicyChoice::Never, machine = none,
              origin = "reasoning: (§3.9): a creation after the loading moves the counter of C-3",
              sources = "project, session", writer = author)]
    pub policy: PolicyChoice,
}

/// The settings `shader.unforeseen.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader.unforeseen_settings", version = 1, default)]
#[settings(domain = "shader.unforeseen", group = none)]
pub(crate) struct ShaderUnforeseenSettings {
    /// What an unforeseen case is drawn with.
    #[setting(default = FallbackChoice::Branching, machine = none,
              origin = "reasoning: (EX-21): the same image",
              sources = "project", writer = author)]
    pub fallback: FallbackChoice,

    /// The places of the queue the tables deposit their unforeseen cases in.
    #[reflect(range(16..=65_536), unit = "count(places)")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: (§9): emptied at each point of service, it holds the new cases of one image; about ten per new matter, so more than twenty new matters in one image; a lost deposit comes back at the next draw, counted",
              sources = "project", writer = author,
              takes_effect = reload(module, reason = "the queue is made with the module"))]
    pub queue_slots: u32,

    /// The distinct cases captured.
    #[reflect(range(64..=1_048_576), unit = "count(cases)")]
    #[setting(default = 4_096, machine = none,
              origin = "reasoning: (§9): twice the 2,000 pipelines of the game of the target of Q-4: even a whole missing inventory is captured",
              sources = "project", writer = author,
              takes_effect = reload(module, reason = "the capture is reserved with the module"))]
    pub distinct_slots: u32,
}

/// The settings `shader.prepare.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader.prepare_settings", version = 1, default)]
#[settings(domain = "shader.prepare", group = none)]
pub(crate) struct ShaderPrepareSettings {
    /// The order of the creations of the gate.
    #[setting(default = OrderChoice::LongestFirst, machine = none,
              origin = "fact: Graham, 1969: the gate ends at most at 4/3 of the optimum with m creators; bench/pipelines-chargement compares the three orders",
              sources = "project", writer = author,
              takes_effect = reload(module, reason = "taken at the next loading"))]
    pub order: OrderChoice,

    /// The creations handed to the layer at once. Empty (`{}` in a file, `null` in JSON): the
    /// rule `auto`, `shader.prepare.in_flight_per_core` times the allowed cores read
    /// (`cpu.allowed_units`).
    #[reflect(range(1..=4_096), unit = "count(creations)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: (§3.8): empty is the rule auto; the compiler of the system spreads over its own threads, each with one creation running and one waiting",
              sources = "project, user", writer = author)]
    pub in_flight: Option<u32>,

    /// The creations in flight per allowed core under the rule `auto` of
    /// `shader.prepare.in_flight` (when it is empty).
    #[reflect(range(1..=16), unit = "count(creations)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: (§3.8, §9): the compiler of pipelines of Metal spreads over its own threads; one creation running and one waiting per core, so that a thread that ends finds the next at once; to measure by bench/pipelines-chargement on each API",
              sources = "project, platform, user", writer = author)]
    pub in_flight_per_core: u32,

    /// How long the gate may stay closed before it is said.
    #[reflect(range(100..=600_000), unit = "ms")]
    #[setting(default = 10_000, machine = none,
              origin = "reasoning: (§9): 2,000 pipelines at 50 ms take about 6 s on sixteen workers; 10 s says an abnormal gate on an ordinary machine",
              sources = "project, user", writer = author)]
    pub warn_after_ms: u32,

    /// How long before the module tries again a step refused with nothing of its own left to ask
    /// its service: a building of the table the scheduler did not take (not when it stops),
    /// pipelines the layer had no place to take back (its queue of retirements full). A fallback
    /// still held and a full table of pipelines wait for the layer to give a pipeline back
    /// instead. Never a period: no due while nothing is refused.
    #[reflect(range(1..=60_000), unit = "ms")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: (docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md amendment 4 line 5): a refusal of the scheduler or a full queue of retirements clears within a few images; 100 ms tries again at most ten times a second, never at each image",
              sources = "project, user", writer = author)]
    pub retry_ms: u32,
}

/// The settings `shader.inventory.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader.inventory_settings", version = 1, default)]
#[settings(domain = "shader.inventory", group = none)]
pub(crate) struct ShaderInventorySettings {
    /// Whether the unforeseen cases are captured. Empty: the rule of the host, on in the editor
    /// and in a host of development, off in a shipped game.
    #[setting(default = None, machine = none,
              origin = "reasoning: (§9): the unforeseen cases are looked for in development; no cost in a shipped game",
              sources = "project, session", writer = author)]
    pub capture: Option<bool>,
}

/// The settings `shader.package.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader.package_settings", version = 1, default)]
#[settings(domain = "shader.package", group = none)]
pub(crate) struct ShaderPackageSettings {
    /// The folder the packages are read from at the opening. Empty: the rule, the output of the
    /// preparation of the project, which the module reads in its project once the host gives a
    /// module the folder of its project; until then, empty reads no package at the opening, and a
    /// folder named here, or `shader.package.load`, reads them.
    #[setting(default = None, machine = none,
              origin = "reasoning: (§9): the output of the preparation of the project; its folder is given to a module by a request of amendment 3 point 28",
              sources = "project", writer = author,
              takes_effect = reload(module, reason = "the packages are read at the opening of the module"))]
    pub dir: Option<String>,

    /// Whether the bytes of the artifacts stay after the gate. Empty: the rule, given back
    /// in a shipped game (nothing can create after the gate), kept elsewhere.
    #[setting(default = None, machine = none,
              origin = "reasoning: (§3.10): given back when nothing can create after the gate",
              sources = "project, platform", writer = author,
              takes_effect = reload(module, reason = "taken at the opening of the module"))]
    pub keep_bytes: Option<KeepBytesChoice>,

    /// The most bytes a file of a package may hold: a longer file is refused before it is read
    /// (`shader.package_unreadable`), so that a path that names no package never asks the memory of
    /// its length.
    #[reflect(range(1_048_576..=68_719_476_736), unit = "bytes")]
    #[setting(default = 1_073_741_824, machine = none,
              origin = "reasoning: (§3.10): a game of 2,000 programs weighs 20 to 60 MiB per API; 1 GiB holds that many times over and still refuses a file that is no package",
              sources = "project, platform", writer = author)]
    pub max_bytes: u64,

    /// The size of the parts a package longer than it is hashed in, each by a work of the
    /// background of its own, then joined: the same hash as one pass, on as many workers. Rounded
    /// down to a power of two of 1 KiB.
    #[reflect(range(131_072..=1_073_741_824), unit = "bytes")]
    #[setting(default = 4_194_304, machine = none,
              origin = "to_measure: not measured yet; a bench of the reading of a package confirms it (below 128 KiB the hashing in parallel is slower than one pass)",
              sources = "project, platform", writer = author)]
    pub parallel_hash_bytes: u64,
}

/// The settings `shader.pieces.*`. Read from the lot `shader-morceaux`: until then every
/// pipeline is whole.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader.pieces_settings", version = 1, default)]
#[settings(domain = "shader.pieces", group = none)]
pub(crate) struct ShaderPiecesSettings {
    /// Whole pipelines or linked pieces. Not read yet: every pipeline is whole until the pieces come.
    #[setting(default = PiecesChoice::Auto, machine = none,
              origin = "to_measure: B-GPU-7 says whether the pieces win past the noise (DEC-130)",
              sources = "platform", writer = author,
              takes_effect = reload(module, reason = "taken at the next loading"))]
    pub mode: PiecesChoice,
}

/// The settings `shader.reload.*`. `enabled` is read now by the rule of
/// `shader.package.keep_bytes` (a host that reloads keeps the bytes); the reloading itself, and
/// `vulkan_shader_objects`, come with the lot of the reloading: until then nothing reloads.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader.reload_settings", version = 1, default)]
#[settings(domain = "shader.reload", group = none)]
pub(crate) struct ShaderReloadSettings {
    /// Whether the shaders reload. Empty: the rule of the host, on in the editor, off
    /// elsewhere; absent from a shipped game (EX-17).
    #[setting(default = None, machine = none,
              origin = "reasoning: (§9): the editor iterates on its shaders",
              sources = "session", writer = author)]
    pub enabled: Option<bool>,

    /// The objects of shaders of Vulkan on reloading. Not read yet: it comes with the reloading.
    #[setting(default = ShaderObjectsChoice::Auto, machine = none,
              origin = "reasoning: (T-GPU-13): on where the extension is read, it removes the creation of a pipeline per iteration",
              sources = "session", writer = author)]
    pub vulkan_shader_objects: ShaderObjectsChoice,
}

/// The settings `shader.check.*`. Read by the check of the variant with branches (the lot of
/// the measure of the axes).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader.check_settings", version = 1, default)]
#[settings(domain = "shader.check", group = none)]
pub(crate) struct ShaderCheckSettings {
    /// The steps of the target, per channel, the variant with branches may differ by. Not read yet:
    /// it comes with the check of the branches.
    #[reflect(range(0..=255), unit = "count(steps)")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: (§3.9): one step of quantization of the target, the rounding of one operation fused otherwise",
              sources = "project", writer = author)]
    pub branching_tolerance: u32,

    /// The relative difference allowed on a floating target, above the floor of the format. Not read
    /// yet: it comes with the check of the branches.
    #[reflect(range(0.0..=0.0625), unit = "none")]
    #[setting(default = 0.000_976_562_5, machine = none,
              origin = "reasoning: (§3.9): 2^-10, the gap between two neighbouring floats of 16 bits around 1",
              sources = "project", writer = author)]
    pub branching_tolerance_relative: f32,
}

/// Setting bound (shader.commands.list_limit): one entry at least, so that a page moves forward.
pub(crate) const LIST_LIMIT_LOWEST: u32 = 1;
/// Setting bound (shader.commands.list_limit): the default of `command.list_limit_max`, which a
/// crate of a module does not read.
pub(crate) const LIST_LIMIT_HIGHEST: u32 = 1_000;

/// The settings `shader.commands.*`: the page of the commands that list.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader.commands_settings", version = 1, default)]
#[settings(domain = "shader.commands", group = none)]
pub(crate) struct ShaderCommandsSettings {
    /// The entries of a page of `shader.pipeline.list` when the call names none, and the most
    /// packages refused kept for `shader.package.list`.
    #[reflect(range(LIST_LIMIT_LOWEST..=LIST_LIMIT_HIGHEST), unit = "count(entries)")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: the page of command.list_limit, which a crate of a module does not read; an entry of shader.pipeline.list holds under 200 bytes in JSON, a page under 20 KiB; a package refused is rarer than a pipeline, and its entry holds a path, a cause and what to do",
              sources = "project, platform, user, session", writer = author)]
    pub list_limit: u32,
}

/// Declares, from one list of the sets of the module, each written once: the list of their
/// declarations, the values the module holds (one field per set), the reading of them at the
/// preparation, and the writing of one changed.
macro_rules! setting_sets {
    ($($(#[$meta:meta])* $field:ident: $ty:ty,)+) => {
        /// Every set of settings of the module, in the order they are declared.
        pub const SETTING_SETS: &[&t3dd_settings::SettingSetDecl] = &[$(<$ty>::DECL),+];

        /// The settings the module holds, one value per set.
        #[derive(Clone, Debug, PartialEq, Default)]
        pub(crate) struct ShaderSettings {
            $($(#[$meta])* pub $field: $ty,)+
        }

        impl ShaderSettings {
            /// The values the preparation of the module reads: each set's, or its default.
            pub(crate) fn read(context: &mut t3dd_module::PrepareContext<'_>) -> Self {
                Self {
                    $($field: context.settings_or_default(<$ty>::DECL),)+
                }
            }

            /// Writes the set `values` into its field: whether it was one of the module's.
            pub(crate) fn write(&mut self, values: &dyn t3dd_settings::SettingSetValue) -> bool {
                $(if let Some(value) = t3dd_reflect::value_as::<$ty>(values) {
                    self.$field = value.clone();
                    return true;
                })+
                false
            }
        }
    };
}

setting_sets! {
    /// `shader.after_load.*`.
    after_load: ShaderAfterLoadSettings,
    /// `shader.unforeseen.*`.
    unforeseen: ShaderUnforeseenSettings,
    /// `shader.prepare.*`.
    prepare: ShaderPrepareSettings,
    /// `shader.inventory.*`.
    inventory: ShaderInventorySettings,
    /// `shader.package.*`.
    package: ShaderPackageSettings,
    /// `shader.pieces.*`.
    pieces: ShaderPiecesSettings,
    /// `shader.reload.*`.
    reload: ShaderReloadSettings,
    /// `shader.check.*`.
    check: ShaderCheckSettings,
    /// `shader.commands.*`.
    commands: ShaderCommandsSettings,
}

/// What the rules of the settings read of the host and of the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HostRules {
    /// The host is an editor or a host of development: the unforeseen cases are captured, the
    /// entries of the inventory of development enter the gate.
    pub development: bool,
    /// The cores the process may use.
    pub allowed_units: u32,
    /// The host is an editor: the shaders reload there (`shader.reload.enabled`).
    pub editor: bool,
}

impl HostRules {
    /// The rules read from the facts of the machine: a host whose kind or profile is not said is
    /// taken as one of development (the capture costs little; a shipped game says its profile).
    pub(crate) fn of(facts: &FactSet) -> Self {
        let text = |name| match facts.get(name) {
            FactValue::Text(text) => Some(text),
            _ => None,
        };
        let editor = text(fact_names::HOST_KIND)
            .and_then(|kind| HostKind::parse(kind).ok())
            .is_some_and(|kind| kind == HostKind::Editor);
        let shipped = text(fact_names::HOST_PROFILE)
            .and_then(|profile| HostProfile::parse(profile).ok())
            .is_some_and(|profile| profile == HostProfile::ShippedGame);
        let allowed_units = match facts.get(fact_names::CPU_ALLOWED_UNITS) {
            FactValue::Unsigned(units) => u32::try_from(*units).unwrap_or(u32::MAX).max(1),
            _ => 1,
        };
        Self {
            development: editor || !shipped,
            allowed_units,
            editor,
        }
    }
}

impl ShaderSettings {
    /// The most packages refused kept: `shader.commands.list_limit`.
    pub(crate) fn refusals_kept(&self) -> usize {
        usize::try_from(self.commands.list_limit).unwrap_or(usize::MAX)
    }

    /// The configuration of the system, the rules `auto` resolved by `rules`.
    pub(crate) fn config(&self, rules: HostRules) -> ShaderConfig {
        ShaderConfig {
            fallback: match self.unforeseen.fallback {
                FallbackChoice::Branching => UnforeseenFallback::Branching,
                FallbackChoice::Neutral => UnforeseenFallback::Neutral,
                FallbackChoice::Skip => UnforeseenFallback::Skip,
            },
            order: match self.prepare.order {
                OrderChoice::LongestFirst => PrepareOrder::LongestFirst,
                OrderChoice::FirstUse => PrepareOrder::FirstUse,
                OrderChoice::Declared => PrepareOrder::Declared,
            },
            in_flight: self
                .prepare
                .in_flight
                .unwrap_or_else(|| {
                    rules
                        .allowed_units
                        .saturating_mul(self.prepare.in_flight_per_core)
                })
                .max(1),
            policy: match self.after_load.policy {
                PolicyChoice::Never => AfterLoadPolicy::Never,
                PolicyChoice::FastLink => AfterLoadPolicy::FastLink,
                PolicyChoice::Background => AfterLoadPolicy::Background,
                PolicyChoice::WaitOffline => AfterLoadPolicy::WaitOffline,
            },
            capture: self.inventory.capture.unwrap_or(rules.development),
            development: rules.development,
            // Its rule is read by the system against the policy in force (`keeps_bytes`).
            keep_bytes: self
                .package
                .keep_bytes
                .map(|choice| choice == KeepBytesChoice::Keep),
            reload: self.reload.enabled.unwrap_or(rules.editor),
            distinct_slots: self.unforeseen.distinct_slots,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rules `auto` are resolved by the host: a shipped game captures nothing and gives the
    /// bytes back; an editor captures and keeps them; the creations in flight are twice the
    /// cores.
    #[test]
    fn the_rules_follow_the_host() {
        let settings = ShaderSettings::default();
        let shipped = HostRules {
            development: false,
            allowed_units: 8,
            editor: false,
        };
        let config = settings.config(shipped);
        assert!(!config.capture);
        assert!(!config.keeps_bytes());
        assert_eq!(config.in_flight, 16);
        assert_eq!(config.policy, AfterLoadPolicy::Never);
        let editor = FactSet::new()
            .with(fact_names::HOST_KIND, FactValue::Text("editor".into()))
            .with(fact_names::CPU_ALLOWED_UNITS, FactValue::Unsigned(4));
        let rules = HostRules::of(&editor);
        assert_eq!(
            rules,
            HostRules {
                development: true,
                allowed_units: 4,
                editor: true,
            }
        );
        assert!(settings.config(rules).capture);
        // The reloading follows the host when it is empty: on in the editor, off elsewhere.
        // Fault seen failing: an empty `shader.reload.enabled` read as off in the editor.
        assert!(settings.config(rules).reload);
        assert!(!settings.config(shipped).reload);
        // The factor of the rule `auto` is a setting: three per core gives three times the cores.
        // Fault seen failing: a factor written in the code, which no project could change.
        let mut three = ShaderSettings::default();
        three.prepare.in_flight_per_core = 3;
        assert_eq!(three.config(shipped).in_flight, 24);
    }

    /// The bytes are kept in a shipped game as soon as a creation may come after the gate.
    /// Fault seen failing: a rule read of the host alone, which gave the bytes back under
    /// `background`, so that a creation after the gate found nothing to create from.
    #[test]
    fn the_bytes_follow_the_policy() {
        let shipped = HostRules {
            development: false,
            allowed_units: 8,
            editor: false,
        };
        let mut settings = ShaderSettings::default();
        assert!(!settings.config(shipped).keeps_bytes());
        settings.after_load.policy = PolicyChoice::Background;
        assert!(settings.config(shipped).keeps_bytes());
        settings.after_load.policy = PolicyChoice::Never;
        settings.reload.enabled = Some(true);
        assert!(settings.config(shipped).keeps_bytes());
    }
}
