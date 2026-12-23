//! The settings `render_graph.*` of the lots `graphe-L1`, `graphe-compilation-de-fond` and
//! `graphe-sortie`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/006-surface-de-commande.md` §9, amendment 3 point 9): each declared once with its default,
//! its bounds, its sources and when it takes effect.

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

use crate::compile::{CutsMode, OrderMode};
use crate::graphs::GraphSettings;
use crate::image::PlanSwitches;
use crate::policy::ArenaScope;

macro_rules! choice {
    ($(#[$meta:meta])* $name:ident, $reflect:literal { $($(#[$vmeta:meta])* $variant:ident),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(
            Clone, Copy, PartialEq, Eq, Hash, Debug, Default,
            t3dd_settings::SettingChoice, t3dd_reflect::Reflect,
        )]
        #[reflect(name = $reflect)]
        pub enum $name {
            $($(#[$vmeta])* $variant,)+
        }
    };
}

choice! {
    /// `render_graph.order`: the order of the passes (§3.8).
    OrderChoice, "render_graph.order_choice" {
        /// The pass that lowers the live memory most first.
        #[default]
        Memory,
        /// The order of declaration, the anchors kept.
        Declared,
    }
}

choice! {
    /// `render_graph.alias.mode`: whether the transients share memory (§3.10).
    AliasChoice, "render_graph.alias_choice" {
        /// Shared where the heaps of placement are read.
        #[default]
        Auto,
        /// Each transient at its own place.
        Off,
    }
}

choice! {
    /// `render_graph.cuts.mode`: the cuts at the boundaries of passes (§3.11).
    CutsChoice, "render_graph.cuts_choice" {
        /// The table of policy of the card; precise on a card never measured.
        #[default]
        Auto,
        /// The stages each boundary needs.
        Precise,
        /// One cut « everything before everything » at each boundary.
        Coarse,
    }
}

choice! {
    /// `render_graph.arena.scope`: the arena of the transients (§3.10).
    ArenaChoice, "render_graph.arena_choice" {
        /// The table of policy of the card; one per device when never measured.
        #[default]
        Auto,
        /// One arena per device.
        Device,
        /// One arena per region of the upload ring of its device for each output, an image taking
        /// the one of its region: no wait at the entry of an image on the one before.
        Image,
    }
}

/// The settings `render_graph.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.base_settings", version = 1, default)]
#[settings(domain = "render_graph", group = none)]
pub struct RenderGraphBaseSettings {
    /// The order of the passes: by memory, or as declared.
    #[setting(default = OrderChoice::Memory, machine = none,
              origin = "reasoning: (§3.8): the pass that lowers the live memory first; to measure by bench/graphe-rendu, declared becomes the default if it wins past the noise",
              sources = "project, platform, user, session", writer = author)]
    pub order: OrderChoice,

    /// Whether a kept output unchanged skips its passes, and what serves only it.
    #[setting(default = true, machine = none,
              origin = "reasoning: nothing done twice (D16)",
              sources = "project, platform, user, session", writer = author)]
    pub skip_unchanged: bool,

    /// The places of the queue of the contributions.
    #[reflect(range(4..=4_096), unit = "count(places)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: an editor that opens its layout again deposits half a dozen contributions per window",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the queue is made with the module"))]
    pub contribution_queue: u32,
}

/// The settings `render_graph.alias.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.alias_settings", version = 1, default)]
#[settings(domain = "render_graph.alias", group = none)]
pub struct RenderGraphAliasSettings {
    /// Whether the transients share memory.
    #[setting(default = AliasChoice::Auto, machine = none,
              origin = "reasoning: a rule read on the hardware: shared where the heaps of placement are read",
              sources = "project, platform, user, session", writer = author)]
    pub mode: AliasChoice,
}

/// The settings `render_graph.cuts.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.cuts_settings", version = 1, default)]
#[settings(domain = "render_graph.cuts", group = none)]
pub struct RenderGraphCutsSettings {
    /// The cuts at the boundaries of passes.
    #[setting(default = CutsChoice::Auto, machine = none,
              origin = "fact: Blade, arXiv 2607.26506, 2026: a third won on two discrete cards, 42 % lost on an integrated one; the table of the card decides, precise unmeasured",
              sources = "project, platform, user, session", writer = author)]
    pub mode: CutsChoice,
}

/// The settings `render_graph.arena.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.arena_settings", version = 1, default)]
#[settings(domain = "render_graph.arena", group = none)]
pub struct RenderGraphArenaSettings {
    /// The arena of the transients.
    #[setting(default = ArenaChoice::Auto, machine = none,
              origin = "reasoning: (§3.10): the memory first, one arena per device, to confirm by the bench",
              sources = "project, platform, user, session", writer = author)]
    pub scope: ArenaChoice,
}

/// The settings `render_graph.policy.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.policy_settings", version = 1, default)]
#[settings(domain = "render_graph.policy", group = none)]
pub struct RenderGraphPolicySettings {
    /// Whether a card never measured is measured at its first opening. Not read yet: it arrives
    /// with the measures of the table of policy.
    #[setting(default = false, machine = none,
              origin = "reasoning: a measure in the background never starts without being asked",
              sources = "project, platform, user, session", writer = author)]
    pub measure_on_first_open: bool,
}

/// The settings `render_graph.extent.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.extent_settings", version = 1, default)]
#[settings(domain = "render_graph.extent", group = none)]
pub struct RenderGraphExtentSettings {
    /// The headroom of the capacity of a form over the extent it is compiled for.
    #[reflect(range(0..=1_000), unit = "count(thousandths)")]
    #[setting(default = 125, machine = none,
              origin = "reasoning: a window grown by an eighth compiles nothing; to measure by bench/graphe-rendu",
              sources = "project, platform, user, session", writer = author)]
    pub headroom_permille: u32,

    /// How long a capacity too large is kept before a smaller form gives the memory back.
    #[reflect(range(0..=600_000), unit = "ms")]
    #[setting(default = 2_000, machine = none,
              origin = "reasoning: past a gesture of resizing",
              sources = "project, platform, user, session", writer = author)]
    pub shrink_after_ms: u32,
}

/// The settings `render_graph.memory.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.memory_settings", version = 1, default)]
#[settings(domain = "render_graph.memory", group = none)]
pub struct RenderGraphMemorySettings {
    /// The share of the budget of the card past which the memory of a form is said.
    #[reflect(range(1..=1_000), unit = "count(thousandths)")]
    #[setting(default = 250, machine = none,
              origin = "reasoning: transients past a quarter of the budget leave little to the scene",
              sources = "project, platform, user, session", writer = author)]
    pub warn_permille: u32,

    /// How long an arena no form needs is kept before it is given back.
    #[reflect(range(0..=600_000), unit = "ms")]
    #[setting(default = 5_000, machine = none,
              origin = "reasoning: a heap given back then made again during a change of view",
              sources = "project, platform, user, session", writer = author)]
    pub release_after_ms: u32,
}

/// The settings `render_graph.kept.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.kept_settings", version = 1, default)]
#[settings(domain = "render_graph.kept", group = none)]
pub struct RenderGraphKeptSettings {
    /// Whether unchanged passes take their kept tapes back.
    #[setting(default = true, machine = none,
              origin = "reasoning: nothing done twice (D16)",
              sources = "project, platform, user, session", writer = author)]
    pub enabled: bool,
}

/// The settings `render_graph.record.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.record_settings", version = 1, default)]
#[settings(domain = "render_graph.record", group = none)]
pub struct RenderGraphRecordSettings {
    /// Whether a long pass is cut into units recorded in parallel.
    #[setting(default = true, machine = none,
              origin = "reasoning: (§3.13): the recording shared between the workers",
              sources = "project, platform, user, session", writer = author)]
    pub split: bool,
}

/// The settings `render_graph.unused.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.unused_settings", version = 1, default)]
#[settings(domain = "render_graph.unused", group = none)]
pub struct RenderGraphUnusedSettings {
    /// How long a token never resolved is watched before it is said.
    #[reflect(range(100..=600_000), unit = "ms")]
    #[setting(default = 2_000, machine = none,
              origin = "reasoning: past a gesture and a change of view, whatever the cadence of the display",
              sources = "project, platform, user, session", writer = author)]
    pub window_ms: u32,
}

/// The settings `render_graph.stats.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.stats_settings", version = 1, default)]
#[settings(domain = "render_graph.stats", group = none)]
pub struct RenderGraphStatsSettings {
    /// How long the times of the images are kept: `render_graph.timing.read` gives none older
    /// than this behind the newest.
    #[reflect(range(100..=60_000), unit = "ms")]
    #[setting(default = 2_000, machine = none,
              origin = "reasoning: two seconds of the times of the processor of the images, what a person reads of a hitch without a trace",
              sources = "project, platform, user, session", writer = author)]
    pub history_ms: u32,

    /// The fewest images whose times of the processor each output keeps, a ring made with the
    /// image of its form: more when `history_ms` covers more at the period of the fastest output.
    #[reflect(range(1..=4_096), unit = "count(images)")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: two seconds of images at 120 Hz, the window of history_ms at its default",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the ring is made with the image of each form, never on the way of an image"))]
    pub history_images: u32,
}

/// The settings `render_graph.timing.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.timing_settings", version = 1, default)]
#[settings(domain = "render_graph.timing", group = none)]
pub struct RenderGraphTimingSettings {
    /// Whether each pass has a range of time of the card.
    #[setting(default = true, machine = none,
              origin = "to_measure: B-GPU-11, the cost of a range of time per pass (T-EFX-24)",
              sources = "project, platform, user, session", writer = author)]
    pub per_pass: bool,
}

/// The settings `render_graph.limits.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.limits_settings", version = 1, default)]
#[settings(domain = "render_graph.limits", group = none)]
pub struct RenderGraphLimitsSettings {
    /// The most passes of an output.
    #[reflect(range(16..=65_535), unit = "count(passes)")]
    #[setting(default = 4_096, machine = none,
              origin = "reasoning: ten times a complete graph of rendering",
              sources = "project, platform, user, session", writer = author)]
    pub passes: u32,

    /// The most resources of an output.
    #[reflect(range(16..=1_048_575), unit = "count(resources)")]
    #[setting(default = 16_384, machine = none,
              origin = "reasoning: four resources per pass of the bound of the passes",
              sources = "project, platform, user, session", writer = author)]
    pub resources: u32,
}

/// The settings `render_graph.neutral.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.neutral_settings", version = 1, default)]
#[settings(domain = "render_graph.neutral", group = none)]
pub struct RenderGraphNeutralSettings {
    /// The bytes of the neutral buffer of a device: what a read of an imported buffer whose
    /// producer is gone binds, all zeros, and the range it is given.
    #[reflect(range(16..=65_536), unit = "bytes")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: a block of constants as large as a shader reads at once from one binding (16 vectors of four words); the card gives no bound of its own to read",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the neutral buffer is made once per device"))]
    pub buffer_bytes: u32,
}

/// The settings `render_graph.compile.*` (amendment 3 point 9).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.compile_settings", version = 1, default)]
#[settings(domain = "render_graph.compile", group = none)]
pub struct RenderGraphCompileSettings {
    /// How long a compilation whose post the reserve of the jobs refused — or the cases a life
    /// of the module that ended still holds — waits before it is posted again: one post at most
    /// per wait, the form in place kept meanwhile.
    #[reflect(range(1..=10_000), unit = "ms")]
    #[setting(default = 20, machine = none,
              origin = "reasoning: a place of the reserve, or a case of a life that ended, comes free at the end of a work or a step, a millisecond to a few tens; 20 ms leave one or two images of 60 Hz more with the form in place, for at most fifty posts refused a second; to measure if a bench shows the reserve full",
              sources = "project, platform, user, session", writer = author)]
    pub retry_after_ms: u32,
}

/// The settings `render_graph.trial.*` (R5.6).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render_graph.trial_settings", version = 1, default)]
#[settings(domain = "render_graph.trial", group = none)]
pub struct RenderGraphTrialSettings {
    /// The images a new graph loses in a row, by a fault of its passes, before the graph proved
    /// before it draws again; a graph proved that loses as many fails its output.
    #[reflect(range(1..=60), unit = "count(images)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: one loss may come from a list full once, two in a row come from the graph; at 60 Hz the window stays still for two periods",
              sources = "project, platform, user, session", writer = author)]
    pub lost_images: u32,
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
        pub struct RenderGraphSettings {
            $($(#[$meta])* pub $field: $ty,)+
        }

        impl RenderGraphSettings {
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
    /// `render_graph.*`.
    base: RenderGraphBaseSettings,
    /// `render_graph.alias.*`.
    alias: RenderGraphAliasSettings,
    /// `render_graph.cuts.*`.
    cuts: RenderGraphCutsSettings,
    /// `render_graph.arena.*`.
    arena: RenderGraphArenaSettings,
    /// `render_graph.policy.*`.
    policy: RenderGraphPolicySettings,
    /// `render_graph.extent.*`.
    extent: RenderGraphExtentSettings,
    /// `render_graph.memory.*`.
    memory: RenderGraphMemorySettings,
    /// `render_graph.kept.*`.
    kept: RenderGraphKeptSettings,
    /// `render_graph.record.*`.
    record: RenderGraphRecordSettings,
    /// `render_graph.unused.*`.
    unused: RenderGraphUnusedSettings,
    /// `render_graph.stats.*`.
    stats: RenderGraphStatsSettings,
    /// `render_graph.timing.*`.
    timing: RenderGraphTimingSettings,
    /// `render_graph.limits.*`.
    limits: RenderGraphLimitsSettings,
    /// `render_graph.neutral.*`.
    neutral: RenderGraphNeutralSettings,
    /// `render_graph.compile.*`.
    compile: RenderGraphCompileSettings,
    /// `render_graph.trial.*`.
    trial: RenderGraphTrialSettings,
}

impl RenderGraphSettings {
    /// The settings the outputs read.
    pub fn graph_settings(&self) -> GraphSettings {
        GraphSettings {
            order: match self.base.order {
                OrderChoice::Memory => OrderMode::Memory,
                OrderChoice::Declared => OrderMode::Declared,
            },
            alias: self.alias.mode == AliasChoice::Auto,
            cuts: match self.cuts.mode {
                CutsChoice::Auto => None,
                CutsChoice::Precise => Some(CutsMode::Precise),
                CutsChoice::Coarse => Some(CutsMode::Coarse),
            },
            arena: match self.arena.scope {
                ArenaChoice::Auto => None,
                ArenaChoice::Device => Some(ArenaScope::Device),
                ArenaChoice::Image => Some(ArenaScope::Image),
            },
            headroom_permille: self.extent.headroom_permille,
            warn_permille: self.memory.warn_permille,
            switches: PlanSwitches {
                skip_unchanged: self.base.skip_unchanged,
                kept: self.kept.enabled,
                split: self.record.split,
            },
            limit_passes: self.limits.passes,
            limit_resources: self.limits.resources,
            timing: self.timing.per_pass,
            unused_window_ns: t3dd_base::NanoDuration::from_millis(u64::from(
                self.unused.window_ms,
            ))
            .0,
            shrink_after_ns: t3dd_base::NanoDuration::from_millis(u64::from(
                self.extent.shrink_after_ms,
            ))
            .0,
            release_after_ns: t3dd_base::NanoDuration::from_millis(u64::from(
                self.memory.release_after_ms,
            ))
            .0,
            neutral_buffer_bytes: u64::from(self.neutral.buffer_bytes),
            timing_images: self.stats.history_images,
            history_ns: t3dd_base::NanoDuration::from_millis(u64::from(self.stats.history_ms)).0,
            trial_lost_images: self.trial.lost_images,
            retry_after_ns: t3dd_base::NanoDuration::from_millis(u64::from(
                self.compile.retry_after_ms,
            ))
            .0,
        }
    }
}
