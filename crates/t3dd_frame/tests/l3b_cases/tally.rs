//! The commands of the boundary of the tests, written once: read by the tests of the boundary
//! and by the tests of the crate itself, which take this file by its path. A tally of digits in the
//! world, a command that appends one (played at node 1, sent by a system or called by a
//! surface), the same as a game action and as a global command (played at node S2 of the main
//! track), a command that folds the value of a block of rows in its order, a read of the tally
//! (played at node 2), the systems that send at each step, the two sets of the settings of the
//! boundary and their reader. The module that takes this file names, for it, the reader of the
//! crate (`BoundarySettingsReader`), its nominal step (`SimStep`) and the commands of the tests
//! (`commands`), each by its own path.

use t3dd_base::{HostSet, KnownModule, ModuleName, MonotonicClock, Rate};
use t3dd_command::{
    BoundaryBudget, CommandId, InputPress, PlayActionSink, PlayArgs, PlayLimits, PlayValues,
    Registry, SourceId, command_args, command_result, command_set,
};
use t3dd_ecs::{
    Component, ComponentSet, DeferredWriter, EcsError, Query, Resource, ResourceDecl, ResourceSet,
    TypeRegistry, World, component_set, system,
};
use t3dd_reflect::{Reflect, TypeDesc, ValueKind};
use t3dd_settings::Settings;

use super::commands::{commands_on, commands_with};
use super::{BoundarySettingsReader, STEP_RESOURCES, SimStep, as_u32, world_value};

/// The digits a call appends, in the order they came: the order of a few calls is read in its
/// digits, which a long run of calls wraps around; the order of a long run in its fold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// The digits, the first one highest.
    pub digits: u64,
    /// Every value appended, folded in its order by an odd factor: no value is lost however
    /// many came after it, and two values that change places change it.
    pub order: u64,
}

/// Fixed (structure): the factor of the fold of a tally, odd so that the fold never forgets a
/// value: the golden ratio of 64 bits of the foundation.
const ORDER_FACTOR: u64 = t3dd_base::mix::GAMMA;

impl Tally {
    /// Appends `digit`, wrapping around past the digits a tally holds, and folds it.
    pub fn append(&mut self, digit: u32) {
        self.digits = self.digits.wrapping_mul(10).wrapping_add(u64::from(digit));
        self.fold(digit);
    }

    /// Folds `value` in the order of the tally, without a digit.
    pub fn fold(&mut self, value: u32) {
        self.order = self
            .order
            .wrapping_mul(ORDER_FACTOR)
            .wrapping_add(u64::from(value));
    }
}

/// Fixed (format): the description of the tally as a resource.
static TALLY_DESC: TypeDesc = TypeDesc::opaque(
    core::any::TypeId::of::<Tally>(),
    "tally.tally",
    ValueKind::Composite,
    None,
);

impl Resource for Tally {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&TALLY_DESC);
}

/// The resources of the tests of the boundary.
pub static TALLY_RESOURCES: ResourceSet = ResourceSet {
    module: "tally",
    resources: &[<Tally as Resource>::DECL],
    events: &[],
};

/// The digit a call appends.
#[command_args]
#[reflect(name = "tally.digit_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DigitArgs {
    /// The digit.
    #[reflect(range(0..=9))]
    pub digit: u32,
}

/// The value of a block of rows a call folds: any whole number of 32 bits.
#[command_args]
#[reflect(name = "tally.block_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlockArgs {
    /// The value of the block.
    pub block: u32,
}

/// The tally a read gives back.
#[command_result]
#[reflect(name = "tally.total", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Total {
    /// The digits.
    pub digits: u64,
}

/// The commands of the module `tally`.
#[command_set(module = "tally")]
pub mod calls {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, InputPress, NoArgs, NoResult, ObserveCtx,
        Plan, PlayCtx, with_resource, with_resource_mut,
    };

    use super::{BlockArgs, DigitArgs, PRESS_DIGIT, Tally, Total};

    /// Fold the value of a block in the order of the tally of the world.
    #[command(name = "tally.block.add", effect = control, alloc_free,
              example(args = r#"{"block": 12}"#))]
    pub fn add_block(
        args: BlockArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        with_resource_mut::<Tally, _>(ctx.world()?, |tally| tally.fold(args.block))?;
        Ok(Applied::Done)
    }

    /// What `tally.block.add` would change.
    #[plan]
    pub fn add_block_plan(_args: &BlockArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Append a digit to the tally of the world.
    #[command(name = "tally.digit.add", effect = control, alloc_free,
              example(args = r#"{"digit": 1}"#))]
    pub fn add_digit(
        args: DigitArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        with_resource_mut::<Tally, _>(ctx.world()?, |tally| tally.append(args.digit))?;
        Ok(Applied::Done)
    }

    /// What `tally.digit.add` would change.
    #[plan]
    pub fn add_digit_plan(_args: &DigitArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Append a digit to the tally of the main track at node S2.
    ///
    /// A global command: the boundary of the main track accepts it, node S2 of its next lot of
    /// service runs it.
    #[command(name = "tally.global.add", effect = control, scope = global, alloc_free,
              example(args = r#"{"digit": 1}"#))]
    pub fn add_global_digit(
        args: DigitArgs,
        result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        add_digit(args, result, ctx)
    }

    /// What `tally.global.add` would change.
    #[plan]
    pub fn add_global_digit_plan(
        _args: &DigitArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Append a digit to the tally of the world, as a game action of the player of its stamp.
    #[command(name = "tally.action.run", play = input, alloc_free,
              example(args = r#"{"digit": 1}"#))]
    pub fn play_digit(args: &DigitArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        with_resource_mut::<Tally, _>(ctx.world(), |tally| tally.append(args.digit))?;
        Ok(NoResult::default())
    }

    /// What `tally.action.run` would change.
    #[plan]
    pub fn play_digit_plan(_args: &DigitArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Append the digit of a press to the tally of the world, as an action of an input.
    #[command(name = "tally.press.run", play = input, alloc_free,
              example(args = r#"{"down": true}"#))]
    pub fn press_digit(args: &InputPress, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        if args.down {
            with_resource_mut::<Tally, _>(ctx.world(), |tally| tally.append(PRESS_DIGIT))?;
        }
        Ok(NoResult::default())
    }

    /// What `tally.press.run` would change.
    #[plan]
    pub fn press_digit_plan(
        _args: &InputPress,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Read the tally of the world, at the boundary.
    #[command(name = "tally.total.get", effect = observe, phase = frame_boundary,
              example(args = "{}"))]
    pub fn total(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Total, CommandError> {
        let Some(world) = ctx.world() else {
            return Ok(Total::default());
        };
        let digits = with_resource::<Tally, _>(world, |tally| tally.digits)?;
        Ok(Total { digits })
    }
}

/// The modules the registry of the tests knows.
static DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("tally"),
    extra_domains: &[],
    hosts: HostSet::ALL,
}];

/// The registry of the commands of the tests of the boundary: the module `tally`, the host of
/// the tests.
pub fn tally_commands() -> Registry {
    tally_commands_on(None)
}

/// The registry of `tally_commands`, reading its deadlines on `clock` when given.
pub fn tally_commands_on(clock: Option<MonotonicClock>) -> Registry {
    commands_on(clock, DIRECTORY, &[&calls::SET])
}

/// The registry of `tally_commands`, its settings of the commands changed by `change`.
pub fn tally_commands_with(
    change: impl FnOnce(&mut t3dd_command::CommandSettingsValues),
) -> Registry {
    let mut settings = t3dd_command::test_support::test_command_settings();
    change(&mut settings);
    commands_with(None, DIRECTORY, &[&calls::SET], &settings)
}

/// The digit a press appends.
pub const PRESS_DIGIT: u32 = 8;

/// A press, as a sampler of the inputs hands it.
struct Press(CommandId, InputPress);

impl PlayArgs for Press {
    fn command(&self) -> CommandId {
        self.0
    }

    fn as_any(&self) -> &dyn core::any::Any {
        &self.1
    }

    fn as_reflect(&self) -> &dyn t3dd_reflect::Reflect {
        &self.1
    }
}

/// Pushes a press of `command` in `sink`, from one source; whether the sink takes it.
pub fn push_press(command: CommandId, sink: &mut dyn PlayActionSink) -> bool {
    let press = Press(command, InputPress { down: true });
    sink.push(command, SourceId::live(1), &press).is_ok()
}

/// The first digit `tally.send` sends at each step.
pub const SENT_FIRST: u32 = 1;

/// The second digit `tally.send` sends at each step.
pub const SENT_SECOND: u32 = 2;

/// A row of the tests, which the system that sends by blocks walks.
#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "tally.row")]
pub struct Row {
    /// A value, unread.
    pub value: u32,
}

/// The types of the tests of the boundary.
pub static TALLY_TYPES: ComponentSet = component_set!(tally: Row);

/// The digit `tally.send_too` sends at each step.
pub const SENT_TOO: u32 = 3;

/// Sends one digit at each step, with no constraint of order with `tally.send`.
#[system(module = "tally", always)]
pub fn send_too(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.send::<calls::AddDigitCommand>(DigitArgs { digit: SENT_TOO });
    Ok(())
}

/// Sends one value for each block of rows it walks, the place of the block (its first row over
/// its length), its own: its tasks run on several participants, and an order of blocks other
/// than theirs changes the fold of the tally. The value is sent at the first row of the run,
/// said by its view, as a system cut into blocks must (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 35 point 1).
#[system(module = "tally", always)]
pub fn send_by_blocks(
    mut rows: Query<'_, &Row>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    rows.for_each_chunk(|view| {
        // A run said at its first row holds one row at least.
        if view.rows().say(0).is_err() {
            return;
        }
        let len = t3dd_base::saturated_u32(view.len());
        let first = view.split().first().map_or(0, |row| row.value);
        deferred.send::<calls::AddBlockCommand>(BlockArgs { block: first / len });
    })
}

/// Sends two digits at each step: they are played at the boundary of the next.
#[system(module = "tally", always)]
pub fn send(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.send::<calls::AddDigitCommand>(DigitArgs { digit: SENT_FIRST });
    deferred.send::<calls::AddDigitCommand>(DigitArgs { digit: SENT_SECOND });
    Ok(())
}

/// The budget of the boundary in the settings of the tests.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "tally.boundary_settings", version = 1, default)]
#[settings(domain = "tally.boundary", group = none)]
pub struct TallyBoundarySettings {
    /// Thousandths of a step for the calls of the surfaces.
    #[reflect(range(0..=1000), unit = "count(thousandths)")]
    #[setting(default = 30, machine = none, origin = "reasoning: a value of the tests",
              scope = track, sources = "project, session", writer = author)]
    pub budget_permille: u32,
}

/// The bounds of the game actions in the settings of the tests.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "tally.play_settings", version = 1, default)]
#[settings(domain = "tally.play", group = none)]
pub struct TallyPlaySettings {
    /// Actions per step and per player.
    #[reflect(range(1..=4096), unit = "count(actions)")]
    #[setting(default = 2, machine = none, origin = "reasoning: a value of the tests",
              scope = track, sources = "project, session", writer = author)]
    pub max_per_tick: u32,
}

/// The value of the setting `at` in the copies of `world`, as a `u32`, when it holds its set.
fn read_field(world: &World, at: t3dd_settings::SettingRef) -> Option<u32> {
    as_u32(&world_value(world, at)?)
}

/// The budget the tests set to have a boundary whose budget is spent as soon as it begins.
pub const SPENT_PERMILLE: u32 = 1;

/// `budget`, spent as soon as its boundary begins: `SPENT_PERMILLE` of a step of one nanosecond
/// is nothing, the deadline of the reads is the instant the boundary began, and a call after the
/// first waits for the next boundary, whatever the hour.
pub fn spent(budget: BoundaryBudget) -> BoundaryBudget {
    BoundaryBudget {
        budget_permille: SPENT_PERMILLE,
        step_ns: 1,
        ..budget
    }
}

/// `read_boundary`, but a budget of `SPENT_PERMILLE` written is spent as soon as its boundary
/// begins (`spent`): a call after the first waits for the next boundary.
pub fn read_spent(world: &World, rate: Rate) -> (BoundaryBudget, PlayLimits) {
    let (budget, limits) = read_boundary(world, rate);
    if budget.budget_permille != SPENT_PERMILLE {
        return (budget, limits);
    }
    (spent(budget), limits)
}

/// The budget and the bounds of the tests in the copies of `world`, the declared defaults
/// where it has none: the tests of the crate run boundaries of worlds without these sets.
pub fn read_boundary(world: &World, rate: Rate) -> (BoundaryBudget, PlayLimits) {
    let step_ns = SimStep::of_rate(rate).duration_ns;
    let declared_budget = TallyBoundarySettings::default();
    let declared_play = TallyPlaySettings::default();
    let budget = BoundaryBudget {
        budget_permille: read_field(world, TallyBoundarySettings::BUDGET_PERMILLE)
            .unwrap_or(declared_budget.budget_permille),
        ..BoundaryBudget::with_defaults(step_ns)
    };
    let max_per_tick =
        read_field(world, TallyPlaySettings::MAX_PER_TICK).unwrap_or(declared_play.max_per_tick);
    let values = PlayValues {
        max_per_tick: Some(max_per_tick),
        ..PlayValues::default()
    };
    let play_limits = PlayLimits::from_values(values, rate);
    (budget, play_limits)
}

/// The budget of a boundary without a limit (`BoundaryBudget::budget_ns`).
pub const BUDGET_WITHOUT_LIMIT: u32 = 0;

/// `read_boundary`, the budget of the boundary without a limit: an interruption of a loaded machine
/// never puts a call off to the next boundary.
fn read_without_limit(world: &World, rate: Rate) -> (BoundaryBudget, PlayLimits) {
    let (budget, limits) = read_boundary(world, rate);
    (
        BoundaryBudget {
            budget_permille: BUDGET_WITHOUT_LIMIT,
            ..budget
        },
        limits,
    )
}

/// The types of the worlds of the tally: its rows, the resources of the step and its tally.
pub fn tally_registry() -> TypeRegistry {
    let mut types = TypeRegistry::new();
    types.declare(&TALLY_TYPES);
    types.declare_resources(&STEP_RESOURCES);
    types.declare_resources(&TALLY_RESOURCES);
    types
}

/// The reader of the settings of the boundary of the tests.
pub const TALLY_READER: BoundarySettingsReader = BoundarySettingsReader {
    budget_set: TallyBoundarySettings::DECL,
    limits_set: TallyPlaySettings::DECL,
    read: read_boundary,
};

/// `TALLY_READER`, the budget of the boundary without a limit: for a test whose calls are all applied
/// at one boundary.
pub const UNLIMITED_READER: BoundarySettingsReader = BoundarySettingsReader {
    read: read_without_limit,
    ..TALLY_READER
};
