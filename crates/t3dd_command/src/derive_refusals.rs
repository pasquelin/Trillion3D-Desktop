//! The refusals of the macros of `t3dd_command_macros` at compile time
//! (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/021-commandes-decoupage-en-lots.md` §14, lot L2; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.3): each an example of
//! documentation that must not compile, in a module named after its test. Read only by the
//! tests of the documentation (`cfg(doctest)`). They live here, and not in
//! `t3dd_command_macros`, because they need the registry, which that crate may not depend on:
//! the registry depends on it.
//!
//! A refusal of the expansion has no error code, so an example that does not compile proves
//! its refusal only beside a twin that compiles: `twins_compile` holds, in a module named
//! after each refused example, the same text with its one defect removed. A refusal at
//! compile time by a constant is `E0080`; a type that is not `Copy`, or not the one asked,
//! `E0277`; a capability that does not exist, `E0599`: those have their twin too. The texts of
//! the refusals are proven by the tests of `t3dd_command_macros` (`src/set/tests.rs`).

/// The twins of the examples refused below, each in a module named after it: the same text,
/// its one defect removed. They compile.
///
/// ```
/// mod command_without_name_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
///
///         /// Read the demo.
///         #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
///         fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///     }
/// }
///
/// mod command_without_plan_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, ControlCtx, NoArgs, NoResult, ObserveCtx, Plan};
///
///         /// Reset the demo.
///         #[command(name = "demo.state.clear", effect = control, example(args = "{}"))]
///         fn clear(_args: &NoArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// What `demo.state.clear` would change.
///         #[plan]
///         fn clear_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///     }
/// }
///
/// mod context_of_another_class_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
///
///         /// Read the demo.
///         #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
///         fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///     }
/// }
///
/// mod edit_applied_immediately_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, EditCtx, NoArgs, NoResult, ObserveCtx, Plan};
///
///         /// Rename the demo.
///         #[command(name = "demo.name.set", effect = edit, takes_several_boundaries = false, undo = step, example(args = "{}"))]
///         fn rename(_args: &NoArgs, _ctx: &mut EditCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// What `demo.name.set` would change.
///         #[plan]
///         fn rename_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///     }
/// }
///
/// mod background_job_answering_by_return_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, JobCtx, JobStep, NoArgs, NoResult};
///
///         /// Bake the demo.
///         #[command(name = "demo.bake.run", effect = observe, phase = background,
///                   priority = background, resumable = in_process, example(args = "{}"))]
///         fn bake(
///             _args: &NoArgs,
///             _result: &mut NoResult,
///             _ctx: &mut JobCtx<'_>,
///         ) -> Result<JobStep, CommandError> {
///             Ok(JobStep::Done)
///         }
///     }
/// }
///
/// mod command_declared_twice_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
///
///         /// Read the demo.
///         #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
///         fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// List the demos.
///         #[command(name = "demo.state.list", effect = observe, example(args = "{}"))]
///         fn states(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///     }
/// }
///
/// mod topic_without_description_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         /// The demo changed.
///         #[event_topic(name = "demo.state.changed")]
///         pub type StateChanged = t3dd_command::NoResult;
///     }
/// }
///
/// mod mark_on_another_item_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         /// Not a command.
///         pub struct State;
///     }
/// }
///
/// mod game_action_without_alloc_free_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
///
///         #[t3dd_command::command_args]
///         #[reflect(name = "demo.walk_args", default)]
///         #[derive(Clone, Copy, Default)]
///         pub struct WalkArgs {
///             pub x: f32,
///         }
///
///         /// Walk the player of the stamp.
///         #[command(name = "demo.walk.run", play = input, alloc_free, example(args = "{}"))]
///         fn walk(_args: WalkArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// What `demo.walk.run` would change.
///         #[plan]
///         fn walk_plan(_args: &WalkArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///     }
/// }
///
/// mod play_input_refuses_path_argument {
///     use t3dd_reflect::{FieldDesc, Reflect, ReflectError, Reflected, TypeDesc, ValueKind};
///
///     /// The arguments of a sound, its descriptor written by hand.
///     #[derive(Clone, Copy, Default)]
///     pub struct SoundArgs {
///         pub sound: u32,
///     }
///
///     const FIELDS: &[FieldDesc] = &[FieldDesc::of::<u32>("sound")];
///
///     impl Reflected for SoundArgs {
///         const VALUE_KIND: ValueKind = ValueKind::Composite;
///         const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
///             core::any::TypeId::of::<Self>(),
///             "demo.sound_args",
///             1,
///             FIELDS,
///             Some(t3dd_reflect::boxed_default::<SoundArgs>),
///         );
///     }
///
///     impl Reflect for SoundArgs {
///         fn type_desc(&self) -> &'static TypeDesc {
///             Self::TYPE_DESC
///         }
///         fn field(&self, index: usize) -> Option<&dyn Reflect> {
///             (index == 0).then_some(&self.sound as &dyn Reflect)
///         }
///         fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
///             (index == 0).then_some(&mut self.sound as &mut dyn Reflect)
///         }
///         fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
///             *self = *t3dd_reflect::value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
///             Ok(())
///         }
///         fn visit(&self, visitor: &mut dyn t3dd_reflect::ValueVisitor) {
///             t3dd_reflect::visit_composite(self, visitor);
///         }
///     }
///
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
///
///         use super::SoundArgs;
///
///         /// Play a sound for the player of the stamp.
///         #[command(name = "demo.sound.run", play = input, alloc_free, example(args = "{}"))]
///         fn sound(_args: SoundArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// What `demo.sound.run` would change.
///         #[plan]
///         fn sound_plan(_args: &SoundArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///     }
/// }
///
/// mod trust_on_arguments_refused {
///     #[t3dd_command::command_args]
///     #[reflect(name = "demo.label_args", default)]
///     #[derive(Default)]
///     pub struct LabelArgs {
///         pub label: String,
///     }
/// }
///
/// mod gesture_without_phase_argument_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, EditCtx, NoResult, ObserveCtx, Plan};
///
///         #[t3dd_command::command_args]
///         #[reflect(name = "demo.gesture_phase", default)]
///         #[derive(Clone, Copy, Default)]
///         pub enum GesturePhase {
///             Begin,
///             #[default]
///             Update,
///             End,
///         }
///
///         #[t3dd_command::command_args]
///         #[reflect(name = "demo.drag_args", default)]
///         #[derive(Clone, Default)]
///         pub struct DragArgs {
///             pub phase: GesturePhase,
///             pub x: f32,
///         }
///
///         /// Drag the demo: one step for the whole gesture.
///         #[command(name = "demo.drag.run", effect = edit, takes_several_boundaries = false, undo = step, gesture = "drag",
///                   example(args = r#"{"phase": "begin"}"#))]
///         fn drag(_args: &DragArgs, _ctx: &mut EditCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// What `demo.drag.run` would change.
///         #[plan]
///         fn drag_plan(_args: &DragArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///     }
/// }
///
/// mod arguments_without_starting_value_refused {
///     #[t3dd_command::command_args]
///     #[reflect(name = "demo.count_args", default)]
///     #[derive(Default)]
///     pub struct CountArgs {
///         pub count: u32,
///     }
/// }
///
/// mod game_action_arguments_too_large_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
///
///         #[t3dd_command::command_args]
///         #[reflect(name = "demo.aim_args", default)]
///         #[derive(Clone, Copy, Default)]
///         pub struct AimArgs {
///             pub at: [f64; 3],
///         }
///
///         /// Aim for the player of the stamp.
///         #[command(name = "demo.aim.run", play = input, alloc_free, example(args = "{}"))]
///         fn aim(_args: AimArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// What `demo.aim.run` would change.
///         #[plan]
///         fn aim_plan(_args: &AimArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///     }
/// }
///
/// mod unknown_capability_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
///
///         /// Read the frame of the demo.
///         #[command(name = "demo.frame.get", effect = observe, requires(gpu, window),
///                   example(args = "{}"))]
///         fn frame(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///     }
/// }
///
/// mod command_arguments_by_value_not_copy_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, NoResult, ObserveCtx};
///
///         #[t3dd_command::command_args]
///         #[reflect(name = "demo.count_args", default)]
///         #[derive(Clone, Copy, Default)]
///         pub struct CountArgs {
///             pub count: u32,
///         }
///
///         /// Count in the demo.
///         #[command(name = "demo.count.get", effect = observe, example(args = "{}"))]
///         fn count(_args: CountArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///     }
/// }
///
/// mod plan_arguments_by_value_not_copy_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, ControlCtx, NoResult, ObserveCtx, Plan};
///
///         #[t3dd_command::command_args]
///         #[reflect(name = "demo.count_args", default)]
///         #[derive(Clone, Copy, Default)]
///         pub struct CountArgs {
///             pub count: u32,
///         }
///
///         /// Count in the demo.
///         #[command(name = "demo.count.set", effect = control, example(args = "{}"))]
///         fn count(_args: &CountArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// What `demo.count.set` would change.
///         #[plan]
///         fn count_plan(_args: CountArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///     }
/// }
///
/// mod plan_arguments_of_another_type_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, ControlCtx, NoResult, ObserveCtx, Plan};
///
///         #[t3dd_command::command_args]
///         #[reflect(name = "demo.count_args", default)]
///         #[derive(Clone, Default)]
///         pub struct CountArgs {
///             pub count: u32,
///         }
///
///         #[t3dd_command::command_args]
///         #[reflect(name = "demo.other_args", default)]
///         #[derive(Clone, Default)]
///         pub struct OtherArgs {
///             pub other: u32,
///         }
///
///         /// Count in the demo.
///         #[command(name = "demo.count.set", effect = control, example(args = "{}"))]
///         fn count(_args: &CountArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// What `demo.count.set` would change.
///         #[plan]
///         fn count_plan(_args: &CountArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///     }
/// }
///
/// mod result_without_starting_value_refused {
///     #[t3dd_command::command_result]
///     #[reflect(name = "demo.count_result", default)]
///     #[derive(Default)]
///     pub struct CountResult {
///         pub count: u32,
///     }
/// }
///
/// mod replacement_outside_the_grammar_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
///
///         /// Read the demo.
///         #[command(name = "demo.state.get", effect = observe, example(args = "{}"),
///                   deprecated(replaced_by = "demo.state.read", until = "P3"))]
///         fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///     }
/// }
///
/// mod end_applied_by_another_class_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{
///             CommandError, EditCtx, JobCtx, JobStep, NoArgs, NoResult, ObserveCtx, Plan,
///         };
///
///         /// Bake the demo.
///         #[command(name = "demo.bake.run", effect = edit, phase = background,
///                   applied_at_boundary = bake_apply, example(args = "{}"))]
///         fn bake(
///             _args: &NoArgs,
///             _result: &mut NoResult,
///             _ctx: &mut JobCtx<'_>,
///         ) -> Result<JobStep, CommandError> {
///             Ok(JobStep::Done)
///         }
///
///         /// What `demo.bake.run` would change.
///         #[plan]
///         fn bake_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///
///         fn bake_apply(
///             _args: &NoArgs,
///             _result: &mut NoResult,
///             _ctx: &mut EditCtx<'_>,
///         ) -> Result<JobStep, CommandError> {
///             Ok(JobStep::Done)
///         }
///     }
/// }
///
/// mod functions_naming_one_type_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
///
///         /// Read the demo.
///         #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
///         fn state_read(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// List the demos.
///         #[command(name = "demo.state.list", effect = observe, example(args = "{}"))]
///         fn state_list(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///     }
/// }
///
/// mod topic_named_as_the_set_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         /// The demo was set.
///         #[event_topic(name = "demo.state.set")]
///         pub type StateSet = t3dd_command::NoResult;
///     }
/// }
///
/// mod named_lifetime_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
///
///         /// Read the demo.
///         #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
///         fn state(_args: &'_ NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///     }
/// }
///
/// mod prepared_off_global_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{
///             Applied, CommandError, ControlCtx, NoArgs, NoResult, ObserveCtx, PersistCtx, Plan,
///             Prepared,
///         };
///
///         /// Save the demo.
///         #[command(name = "demo.state.save", effect = persist, scope = global,
///                   prepared_at_boundary = save_prepare, example(args = "{}"))]
///         fn save(_args: &NoArgs, _ctx: &mut PersistCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// What `demo.state.save` would change.
///         #[plan]
///         fn save_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///
///         fn save_prepare(
///             _args: &NoArgs,
///             _result: &mut NoResult,
///             _ctx: &mut ControlCtx<'_>,
///         ) -> Result<Prepared, CommandError> {
///             Ok(Prepared::Answered(Applied::Done))
///         }
///     }
/// }
///
/// mod prepared_immediate_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{
///             CommandError, ControlCtx, DestroyCtx, NoArgs, NoResult, ObserveCtx, Plan, Prepared,
///         };
///
///         /// Erase the demo.
///         #[command(name = "demo.state.remove", effect = destroy, undone_by = result, scope = global,
///                   prepared_at_boundary = remove_prepare, example(args = "{}"))]
///         fn remove(_args: &NoArgs, _ctx: &mut DestroyCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// What `demo.state.remove` would change.
///         #[plan]
///         fn remove_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///
///         fn remove_prepare(
///             _args: &NoArgs,
///             _result: &mut NoResult,
///             _ctx: &mut ControlCtx<'_>,
///         ) -> Result<Prepared, CommandError> {
///             Ok(Prepared::Later)
///         }
///     }
/// }
///
/// mod prepared_resumable_from_a_checkpoint_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{
///             CommandError, ControlCtx, EditCtx, JobCtx, JobStep, NoArgs, NoResult, ObserveCtx,
///             Plan, Prepared,
///         };
///
///         /// Write the demo, step by step.
///         #[command(name = "demo.state.save", effect = persist, phase = background,
///                   scope = global, resumable = in_process,
///                   prepared_at_boundary = save_prepare, applied_at_boundary = save_apply,
///                   example(args = "{}"))]
///         fn save(
///             _args: &NoArgs,
///             _result: &mut NoResult,
///             _ctx: &mut JobCtx<'_>,
///         ) -> Result<JobStep, CommandError> {
///             Ok(JobStep::Done)
///         }
///
///         /// What `demo.state.save` would change.
///         #[plan]
///         fn save_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///
///         fn save_prepare(
///             _args: &NoArgs,
///             _result: &mut NoResult,
///             _ctx: &mut ControlCtx<'_>,
///         ) -> Result<Prepared, CommandError> {
///             Ok(Prepared::Job(Box::new(0_u32)))
///         }
///
///         fn save_apply(
///             _args: &NoArgs,
///             _result: &mut NoResult,
///             ctx: &mut EditCtx<'_>,
///         ) -> Result<JobStep, CommandError> {
///             let _given_back = ctx.take_handed();
///             Ok(JobStep::Done)
///         }
///     }
/// }
///
/// mod prepared_off_a_job_refused {
///     #[t3dd_command::command_set(module = "demo")]
///     pub mod demo {
///         use t3dd_command::{CommandError, ControlCtx, NoArgs, NoResult, ObserveCtx, Plan};
///
///         /// Reset the demo.
///         #[command(name = "demo.state.clear", effect = control, scope = global,
///                   example(args = "{}"))]
///         fn clear(_args: &NoArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
///             Ok(NoResult::default())
///         }
///
///         /// What `demo.state.clear` would change.
///         #[plan]
///         fn clear_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///             Ok(Plan::default())
///         }
///     }
/// }
/// ```
mod twins_compile {}

/// What the expansion names for itself stays out of the way of the module's own names: a
/// command named `copied`, its arguments by value of a type named `CopiedArguments`, beside a
/// game action that takes the same type by reference; two functions apart by case alone, each
/// with its own declaration.
///
/// ```
/// #[t3dd_command::command_set(module = "demo")]
/// pub mod demo {
///     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx, Plan, PlayCtx};
///
///     #[t3dd_command::command_args]
///     #[reflect(name = "demo.copied_args", default)]
///     #[derive(Clone, Copy, Default)]
///     pub struct CopiedArguments {
///         pub count: u32,
///     }
///
///     /// Copy the demo.
///     #[command(name = "demo.copy.get", effect = observe, example(args = "{}"))]
///     fn copied(_args: CopiedArguments, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///         Ok(NoResult::default())
///     }
///
///     /// Walk the player of the stamp.
///     #[command(name = "demo.walk.run", play = input, alloc_free, example(args = "{}"))]
///     fn walk(_args: &CopiedArguments, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
///         Ok(NoResult::default())
///     }
///
///     /// What `demo.walk.run` would change.
///     #[plan]
///     fn walk_plan(_args: &CopiedArguments, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
///         Ok(Plan::default())
///     }
///
///     /// Read the demo.
///     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
///     fn stateA(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///         Ok(NoResult::default())
///     }
///
///     /// List the demos.
///     #[command(name = "demo.state.list", effect = observe, example(args = "{}"))]
///     fn statea(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
///         Ok(NoResult::default())
///     }
/// }
///
/// assert_eq!(demo::SET.commands.len(), 4);
/// assert!(!core::ptr::eq(demo::SET.commands[2], demo::SET.commands[3]));
/// ```
mod names_of_the_expansion_out_of_the_way {}

mod command_without_name_refused {
    //! A command that does not say its name:
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(effect = observe, example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod command_without_effect_refused {
    //! A command that does not say its class of effect (twin: `command_without_name_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod command_without_description_refused {
    //! A command without its `///` comment (twin: `command_without_name_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod command_without_example_refused {
    //! A command that shows no example call (twin: `command_without_name_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe)]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod command_without_plan_refused {
    //! A command that changes something, without the plan of its dry run:
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, ControlCtx, NoArgs, NoResult};
    //!
    //!     /// Reset the demo.
    //!     #[command(name = "demo.state.clear", effect = control, example(args = "{}"))]
    //!     fn clear(_args: &NoArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod plan_without_command_refused {
    //! A plan whose name names no command of the set, beside the plan of the command (twin:
    //! `command_without_plan_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, ControlCtx, NoArgs, NoResult, ObserveCtx, Plan};
    //!
    //!     /// Reset the demo.
    //!     #[command(name = "demo.state.clear", effect = control, example(args = "{}"))]
    //!     fn clear(_args: &NoArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.state.clear` would change.
    //!     #[plan]
    //!     fn clear_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //!
    //!     /// What a command `clean` would change.
    //!     #[plan]
    //!     fn clean_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod context_of_another_class_refused {
    //! An observation that receives the context of a control:
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, ControlCtx, NoArgs, NoResult};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod handler_of_another_shape_refused {
    //! A handler without its context (twin: `context_of_another_class_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     fn state(_args: &NoArgs) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod generic_handler_refused {
    //! A handler with a parameter of type (twin: `context_of_another_class_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     fn state<T>(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod async_handler_refused {
    //! An `async` handler (twin: `context_of_another_class_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     async fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod arguments_written_refused {
    //! A handler that would change its arguments (twin: `context_of_another_class_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     fn state(_args: &mut NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod unknown_key_refused {
    //! A key the attribute does not know (twin: `context_of_another_class_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, colour = "red", example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod key_given_twice_refused {
    //! A key written twice (twin: `context_of_another_class_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, effect = observe,
    //!               example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod gesture_off_an_edit_refused {
    //! A gesture on an observation (twin: `context_of_another_class_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, gesture = "drag",
    //!               example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod destructive_observation_refused {
    //! `destructive` on an observation (twin: `context_of_another_class_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, destructive, example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod rate_off_a_game_action_refused {
    //! A quota on a command that is not a game action (twin:
    //! `context_of_another_class_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, rate = 30 per second,
    //!               example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod job_key_off_a_background_job_refused {
    //! A rank of job on a command applied at the boundary (twin:
    //! `context_of_another_class_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, priority = background,
    //!               example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod edit_applied_immediately_refused {
    //! An edit `immediate`: the documents are held by the boundary of the track.
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, EditCtx, NoArgs, NoResult, ObserveCtx, Plan};
    //!
    //!     /// Rename the demo.
    //!     #[command(name = "demo.name.set", effect = edit, undo = step, phase = immediate,
    //!               example(args = "{}"))]
    //!     fn rename(_args: &NoArgs, _ctx: &mut EditCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.name.set` would change.
    //!     #[plan]
    //!     fn rename_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod background_job_answering_by_return_refused {
    //! A background job that answers its result instead of running step by step:
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, JobCtx, NoArgs, NoResult};
    //!
    //!     /// Bake the demo.
    //!     #[command(name = "demo.bake.run", effect = observe, phase = background,
    //!               priority = background, resumable = in_process, example(args = "{}"))]
    //!     fn bake(_args: &NoArgs, _ctx: &mut JobCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod command_declared_twice_refused {
    //! Two commands of one name in a set:
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// List the demos.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     fn states(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod topic_without_name_refused {
    //! A topic that does not say its name (twin: `topic_without_description_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     /// The demo changed.
    //!     #[event_topic]
    //!     pub type StateChanged = t3dd_command::NoResult;
    //! }
    //! ```
}

mod topic_without_description_refused {
    //! A topic without its `///` comment:
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     #[event_topic(name = "demo.state.changed")]
    //!     pub type StateChanged = t3dd_command::NoResult;
    //! }
    //! ```
}

mod mark_outside_a_set_refused {
    //! A command marked outside a set (twin: `command_without_name_refused`):
    //!
    //! ```compile_fail
    //! use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //! /// Read the demo.
    //! #[t3dd_command::command(name = "demo.state.get", effect = observe,
    //!                         example(args = "{}"))]
    //! fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!     Ok(NoResult::default())
    //! }
    //! ```
}

mod mark_on_another_item_refused {
    //! A mark of command on a structure:
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     /// Not a command.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     pub struct State;
    //! }
    //! ```
}

mod game_action_of_another_class_refused {
    //! A game action of class `edit` (DEC-136; twin: `game_action_without_alloc_free_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.walk_args", default)]
    //!     #[derive(Clone, Copy, Default)]
    //!     pub struct WalkArgs {
    //!         pub x: f32,
    //!     }
    //!
    //!     /// Walk the player of the stamp.
    //!     #[command(name = "demo.walk.run", play = input, effect = edit, takes_several_boundaries = false, alloc_free,
    //!               example(args = "{}"))]
    //!     fn walk(_args: WalkArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.walk.run` would change.
    //!     #[plan]
    //!     fn walk_plan(_args: &WalkArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod game_action_of_global_scope_refused {
    //! A game action of scope `global` (DEC-136; twin: `game_action_without_alloc_free_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.walk_args", default)]
    //!     #[derive(Clone, Copy, Default)]
    //!     pub struct WalkArgs {
    //!         pub x: f32,
    //!     }
    //!
    //!     /// Walk the player of the stamp.
    //!     #[command(name = "demo.walk.run", play = input, scope = global, alloc_free,
    //!               example(args = "{}"))]
    //!     fn walk(_args: WalkArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.walk.run` would change.
    //!     #[plan]
    //!     fn walk_plan(_args: &WalkArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod game_action_applied_immediately_refused {
    //! A game action applied at once rather than at its step (DEC-136; twin:
    //! `game_action_without_alloc_free_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.walk_args", default)]
    //!     #[derive(Clone, Copy, Default)]
    //!     pub struct WalkArgs {
    //!         pub x: f32,
    //!     }
    //!
    //!     /// Walk the player of the stamp.
    //!     #[command(name = "demo.walk.run", play = input, phase = immediate, alloc_free,
    //!               example(args = "{}"))]
    //!     fn walk(_args: WalkArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.walk.run` would change.
    //!     #[plan]
    //!     fn walk_plan(_args: &WalkArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod game_action_undone_refused {
    //! A game action with a step of undo (DEC-136; twin:
    //! `game_action_without_alloc_free_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.walk_args", default)]
    //!     #[derive(Clone, Copy, Default)]
    //!     pub struct WalkArgs {
    //!         pub x: f32,
    //!     }
    //!
    //!     /// Walk the player of the stamp.
    //!     #[command(name = "demo.walk.run", play = input, undo = step, alloc_free,
    //!               example(args = "{}"))]
    //!     fn walk(_args: WalkArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.walk.run` would change.
    //!     #[plan]
    //!     fn walk_plan(_args: &WalkArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod game_action_without_alloc_free_refused {
    //! A game action that does not say it allocates nothing (DEC-136):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.walk_args", default)]
    //!     #[derive(Clone, Copy, Default)]
    //!     pub struct WalkArgs {
    //!         pub x: f32,
    //!     }
    //!
    //!     /// Walk the player of the stamp.
    //!     #[command(name = "demo.walk.run", play = input, example(args = "{}"))]
    //!     fn walk(_args: WalkArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.walk.run` would change.
    //!     #[plan]
    //!     fn walk_plan(_args: &WalkArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod game_action_arguments_not_copy_refused {
    //! A game action whose arguments are not `Copy` (DEC-136; twin:
    //! `game_action_without_alloc_free_refused`):
    //!
    //! ```compile_fail,E0277
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.walk_args", default)]
    //!     #[derive(Clone, Default)]
    //!     pub struct WalkArgs {
    //!         pub x: f32,
    //!     }
    //!
    //!     /// Walk the player of the stamp.
    //!     #[command(name = "demo.walk.run", play = input, alloc_free, example(args = "{}"))]
    //!     fn walk(_args: WalkArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.walk.run` would change.
    //!     #[plan]
    //!     fn walk_plan(_args: &WalkArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod game_action_arguments_too_large_refused {
    //! A game action whose arguments pass `PLAY_ARGS_MAX_BYTES` (DEC-136):
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.aim_args", default)]
    //!     #[derive(Clone, Copy, Default)]
    //!     pub struct AimArgs {
    //!         pub at: [f64; 3],
    //!         pub path: [[f64; 3]; 8],
    //!     }
    //!
    //!     /// Aim for the player of the stamp.
    //!     #[command(name = "demo.aim.run", play = input, alloc_free, example(args = "{}"))]
    //!     fn aim(_args: AimArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.aim.run` would change.
    //!     #[plan]
    //!     fn aim_plan(_args: &AimArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod play_input_refuses_path_argument {
    //! A game action whose arguments take a path (`FieldFlags::PATH`,
    //! `command.path_in_play_input`): a sound plays by a named event.
    //!
    //! ```compile_fail,E0080
    //! use t3dd_reflect::{FieldDesc, FieldFlags, Reflect, ReflectError, Reflected, TypeDesc, ValueKind};
    //!
    //! /// The arguments of a sound, its descriptor written by hand.
    //! #[derive(Clone, Copy, Default)]
    //! pub struct SoundArgs {
    //!     pub sound: u32,
    //! }
    //!
    //! const FIELDS: &[FieldDesc] = &[FieldDesc::of::<u32>("sound").with_flags(FieldFlags::PATH)];
    //!
    //! impl Reflected for SoundArgs {
    //!     const VALUE_KIND: ValueKind = ValueKind::Composite;
    //!     const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
    //!         core::any::TypeId::of::<Self>(),
    //!         "demo.sound_args",
    //!         1,
    //!         FIELDS,
    //!         Some(t3dd_reflect::boxed_default::<SoundArgs>),
    //!     );
    //! }
    //!
    //! impl Reflect for SoundArgs {
    //!     fn type_desc(&self) -> &'static TypeDesc {
    //!         Self::TYPE_DESC
    //!     }
    //!     fn field(&self, index: usize) -> Option<&dyn Reflect> {
    //!         (index == 0).then_some(&self.sound as &dyn Reflect)
    //!     }
    //!     fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
    //!         (index == 0).then_some(&mut self.sound as &mut dyn Reflect)
    //!     }
    //!     fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
    //!         *self = *t3dd_reflect::value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
    //!         Ok(())
    //!     }
    //!     fn visit(&self, visitor: &mut dyn t3dd_reflect::ValueVisitor) {
    //!         t3dd_reflect::visit_composite(self, visitor);
    //!     }
    //! }
    //!
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
    //!
    //!     use super::SoundArgs;
    //!
    //!     /// Play a sound for the player of the stamp.
    //!     #[command(name = "demo.sound.run", play = input, alloc_free, example(args = "{}"))]
    //!     fn sound(_args: SoundArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.sound.run` would change.
    //!     #[plan]
    //!     fn sound_plan(_args: &SoundArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod trust_on_arguments_refused {
    //! `trusted` on a field of arguments: the trust of a text is said of a result.
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_args]
    //! #[reflect(name = "demo.label_args", default)]
    //! #[derive(Default)]
    //! pub struct LabelArgs {
    //!     #[reflect(trusted)]
    //!     pub label: String,
    //! }
    //! ```
}

mod skip_on_arguments_refused {
    //! `skip` on a field of arguments, whose box is kept from one call to the next and written
    //! by a copy that walks every field (twin: `trust_on_arguments_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_args]
    //! #[reflect(name = "demo.label_args", default)]
    //! #[derive(Default)]
    //! pub struct LabelArgs {
    //!     #[reflect(skip)]
    //!     pub label: String,
    //! }
    //! ```
}

mod reflection_derived_twice_refused {
    //! `Reflect` derived beside `#[command_args]`, which poses it (twin:
    //! `trust_on_arguments_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_args]
    //! #[reflect(name = "demo.label_args", default)]
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! pub struct LabelArgs {
    //!     pub label: String,
    //! }
    //! ```
}

mod arguments_without_starting_value_refused {
    //! Arguments without a starting value for the reader to fill:
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_args]
    //! #[reflect(name = "demo.count_args")]
    //! pub struct CountArgs {
    //!     pub count: u32,
    //! }
    //! ```
}

mod name_longer_than_the_bound_refused {
    //! A name longer than `NAME_MAX_BYTES` (twin: `command_without_name_refused`):
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.a_state_whose_name_goes_on_and_on_past_the_bound_of_names.get",
    //!               effect = observe, example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod name_with_too_many_segments_refused {
    //! A name of three subdomains (twin: `command_without_name_refused`):
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.a.b.state.get", effect = observe, example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod name_segment_outside_the_grammar_refused {
    //! A segment with a capital (twin: `command_without_name_refused`):
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.State.get", effect = observe, example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod verb_outside_the_list_refused {
    //! A last segment that is no verb of the closed list (twin: `command_without_name_refused`):
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.fetch", effect = observe, example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod summary_too_long_refused {
    //! A summary of more than `SUMMARY_MAX_CHARS` characters (twin:
    //! `command_without_name_refused`):
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo, its state, its counters, its players, its world, its settings,
    //!     /// its modules, its tracks, its history and everything else it holds.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod module_of_two_segments_refused {
    //! A module named with a dot: a module is one segment (twin:
    //! `command_without_name_refused`):
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo.sub")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod topic_name_outside_the_grammar_refused {
    //! A topic named with a capital (twin: `topic_without_description_refused`):
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     /// The demo changed.
    //!     #[event_topic(name = "demo.state.Changed")]
    //!     pub type StateChanged = t3dd_command::NoResult;
    //! }
    //! ```
}

mod gesture_without_phase_argument_refused {
    //! A gesture command whose arguments have no `phase`:
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, EditCtx, NoResult, ObserveCtx, Plan};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.drag_args", default)]
    //!     #[derive(Clone, Default)]
    //!     pub struct DragArgs {
    //!         pub x: f32,
    //!     }
    //!
    //!     /// Drag the demo: one step for the whole gesture.
    //!     #[command(name = "demo.drag.run", effect = edit, takes_several_boundaries = false, undo = step, gesture = "drag",
    //!               example(args = "{}"))]
    //!     fn drag(_args: &DragArgs, _ctx: &mut EditCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.drag.run` would change.
    //!     #[plan]
    //!     fn drag_plan(_args: &DragArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod gesture_kind_of_two_segments_refused {
    //! A kind of gesture with a dot: a name of one segment is checked whole (twin:
    //! `gesture_without_phase_argument_refused`):
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, EditCtx, NoResult, ObserveCtx, Plan};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.gesture_phase", default)]
    //!     #[derive(Clone, Copy, Default)]
    //!     pub enum GesturePhase {
    //!         Begin,
    //!         #[default]
    //!         Update,
    //!         End,
    //!     }
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.drag_args", default)]
    //!     #[derive(Clone, Default)]
    //!     pub struct DragArgs {
    //!         pub phase: GesturePhase,
    //!         pub x: f32,
    //!     }
    //!
    //!     /// Drag the demo: one step for the whole gesture.
    //!     #[command(name = "demo.drag.run", effect = edit, takes_several_boundaries = false, undo = step, gesture = "drag.left",
    //!               example(args = r#"{"phase": "begin"}"#))]
    //!     fn drag(_args: &DragArgs, _ctx: &mut EditCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.drag.run` would change.
    //!     #[plan]
    //!     fn drag_plan(_args: &DragArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod unknown_capability_refused {
    //! A capability that does not exist:
    //!
    //! ```compile_fail,E0599
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the frame of the demo.
    //!     #[command(name = "demo.frame.get", effect = observe, requires(gpu, screen),
    //!               example(args = "{}"))]
    //!     fn frame(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod command_arguments_by_value_not_copy_refused {
    //! A command that takes by value arguments that are not `Copy`: a call copies them out of
    //! the value the reader filled, never clones them.
    //!
    //! ```compile_fail,E0277
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoResult, ObserveCtx};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.count_args", default)]
    //!     #[derive(Clone, Default)]
    //!     pub struct CountArgs {
    //!         pub count: u32,
    //!     }
    //!
    //!     /// Count in the demo.
    //!     #[command(name = "demo.count.get", effect = observe, example(args = "{}"))]
    //!     fn count(_args: CountArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod plan_arguments_by_value_not_copy_refused {
    //! A plan that takes by value arguments that are not `Copy`:
    //!
    //! ```compile_fail,E0277
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, ControlCtx, NoResult, ObserveCtx, Plan};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.count_args", default)]
    //!     #[derive(Clone, Default)]
    //!     pub struct CountArgs {
    //!         pub count: u32,
    //!     }
    //!
    //!     /// Count in the demo.
    //!     #[command(name = "demo.count.set", effect = control, example(args = "{}"))]
    //!     fn count(_args: &CountArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.count.set` would change.
    //!     #[plan]
    //!     fn count_plan(_args: CountArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod plan_arguments_of_another_type_refused {
    //! A plan whose arguments are another type than those of its command:
    //!
    //! ```compile_fail,E0277
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, ControlCtx, NoResult, ObserveCtx, Plan};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.count_args", default)]
    //!     #[derive(Clone, Default)]
    //!     pub struct CountArgs {
    //!         pub count: u32,
    //!     }
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.other_args", default)]
    //!     #[derive(Clone, Default)]
    //!     pub struct OtherArgs {
    //!         pub other: u32,
    //!     }
    //!
    //!     /// Count in the demo.
    //!     #[command(name = "demo.count.set", effect = control, example(args = "{}"))]
    //!     fn count(_args: &CountArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.count.set` would change.
    //!     #[plan]
    //!     fn count_plan(_args: &OtherArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod result_without_starting_value_refused {
    //! A result without a starting value for the handler to fill:
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_result]
    //! #[reflect(name = "demo.count_result")]
    //! pub struct CountResult {
    //!     pub count: u32,
    //! }
    //! ```
}

mod replacement_outside_the_grammar_refused {
    //! A former name whose replacement is no command name: its last segment is no verb.
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"),
    //!               deprecated(replaced_by = "demo.state.fetch", until = "P3"))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod end_applied_by_another_class_refused {
    //! A job of class `control` whose end would be applied to a document at the boundary:
    //! only a job of class `edit`, `persist` or `destroy` changes one.
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{
    //!         CommandError, EditCtx, JobCtx, JobStep, NoArgs, NoResult, ObserveCtx, Plan,
    //!     };
    //!
    //!     /// Bake the demo.
    //!     #[command(name = "demo.bake.run", effect = control, phase = background,
    //!               applied_at_boundary = bake_apply, example(args = "{}"))]
    //!     fn bake(
    //!         _args: &NoArgs,
    //!         _result: &mut NoResult,
    //!         _ctx: &mut JobCtx<'_>,
    //!     ) -> Result<JobStep, CommandError> {
    //!         Ok(JobStep::Done)
    //!     }
    //!
    //!     /// What `demo.bake.run` would change.
    //!     #[plan]
    //!     fn bake_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //!
    //!     fn bake_apply(
    //!         _args: &NoArgs,
    //!         _result: &mut NoResult,
    //!         _ctx: &mut EditCtx<'_>,
    //!     ) -> Result<JobStep, CommandError> {
    //!         Ok(JobStep::Done)
    //!     }
    //! }
    //! ```
}

mod command_under_condition_refused {
    //! A command under `#[cfg(…)]`, whose declaration would stay when it goes (twin:
    //! `command_without_name_refused`):
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     #[cfg(not(any()))]
    //!     fn state(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod functions_naming_one_type_refused {
    //! Two functions that would name one type, `StateReadCommand`. Without the check of the
    //! set, the compiler fails anyway, on the type defined twice (`E0428`): this example proves
    //! the refusal, not its text, which the tests of `t3dd_command_macros` prove
    //! (`declaration_needs_its_parts`).
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     fn state_read(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// List the demos.
    //!     #[command(name = "demo.state.list", effect = observe, example(args = "{}"))]
    //!     fn state__read(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod topic_named_as_the_set_refused {
    //! A topic whose static would be the list of the set, `SET`. Without the check of the set,
    //! the compiler fails anyway, on the static defined twice (`E0428`): this example proves the
    //! refusal, not its text, which the tests of `t3dd_command_macros` prove
    //! (`marks_stand_on_their_items`).
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     /// The demo was set.
    //!     #[event_topic(name = "demo.state.set")]
    //!     pub type Set = t3dd_command::NoResult;
    //! }
    //! ```
}

mod named_lifetime_refused {
    //! A handler that ties its arguments to its context by a lifetime it names: the shims give
    //! each a lifetime of its own, so the set asks for `'_`.
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};
    //!
    //!     /// Read the demo.
    //!     #[command(name = "demo.state.get", effect = observe, example(args = "{}"))]
    //!     fn state<'a>(_args: &'a NoArgs, _ctx: &ObserveCtx<'a>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //! }
    //! ```
}

mod gesture_phase_not_a_choice_refused {
    //! A gesture command whose argument `phase` is a number: the boundary reads it by the rank
    //! of a variant of `begin`, `update` and `end` (twin:
    //! `gesture_without_phase_argument_refused`).
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, EditCtx, NoResult, ObserveCtx, Plan};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.gesture_phase", default)]
    //!     #[derive(Clone, Copy, Default)]
    //!     pub enum GesturePhase {
    //!         Begin,
    //!         #[default]
    //!         Update,
    //!         End,
    //!     }
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.drag_args", default)]
    //!     #[derive(Clone, Default)]
    //!     pub struct DragArgs {
    //!         pub phase: u32,
    //!         pub x: f32,
    //!     }
    //!
    //!     /// Drag the demo: one step for the whole gesture.
    //!     #[command(name = "demo.drag.run", effect = edit, takes_several_boundaries = false, undo = step, gesture = "drag",
    //!               example(args = r#"{"phase": "begin"}"#))]
    //!     fn drag(_args: &DragArgs, _ctx: &mut EditCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.drag.run` would change.
    //!     #[plan]
    //!     fn drag_plan(_args: &DragArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod gesture_phase_out_of_order_refused {
    //! A gesture command whose argument `phase` is a choice in another order: `update` would
    //! read as `begin` (twin: `gesture_without_phase_argument_refused`).
    //!
    //! ```compile_fail,E0080
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{CommandError, EditCtx, NoResult, ObserveCtx, Plan};
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.gesture_phase", default)]
    //!     #[derive(Clone, Copy, Default)]
    //!     pub enum GesturePhase {
    //!         #[default]
    //!         Update,
    //!         Begin,
    //!         End,
    //!     }
    //!
    //!     #[t3dd_command::command_args]
    //!     #[reflect(name = "demo.drag_args", default)]
    //!     #[derive(Clone, Default)]
    //!     pub struct DragArgs {
    //!         pub phase: GesturePhase,
    //!         pub x: f32,
    //!     }
    //!
    //!     /// Drag the demo: one step for the whole gesture.
    //!     #[command(name = "demo.drag.run", effect = edit, takes_several_boundaries = false, undo = step, gesture = "drag",
    //!               example(args = r#"{"phase": "begin"}"#))]
    //!     fn drag(_args: &DragArgs, _ctx: &mut EditCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.drag.run` would change.
    //!     #[plan]
    //!     fn drag_plan(_args: &DragArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //! }
    //! ```
}

mod prepared_off_global_refused {
    //! A prepared command of the scope `track`: node S2 of the service lot, which plays the
    //! preparation, serves the global commands only.
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{
    //!         Applied, CommandError, ControlCtx, NoArgs, NoResult, ObserveCtx, PersistCtx, Plan,
    //!         Prepared,
    //!     };
    //!
    //!     /// Save the demo.
    //!     #[command(name = "demo.state.save", effect = persist,
    //!               prepared_at_boundary = save_prepare, example(args = "{}"))]
    //!     fn save(_args: &NoArgs, _ctx: &mut PersistCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.state.save` would change.
    //!     #[plan]
    //!     fn save_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //!
    //!     fn save_prepare(
    //!         _args: &NoArgs,
    //!         _result: &mut NoResult,
    //!         _ctx: &mut ControlCtx<'_>,
    //!     ) -> Result<Prepared, CommandError> {
    //!         Ok(Prepared::Answered(Applied::Done))
    //!     }
    //! }
    //! ```
}

mod prepared_immediate_refused {
    //! A prepared command `immediate`: it waits for node S2 of the service lot.
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{
    //!         CommandError, ControlCtx, DestroyCtx, NoArgs, NoResult, ObserveCtx, Plan, Prepared,
    //!     };
    //!
    //!     /// Erase the demo.
    //!     #[command(name = "demo.state.remove", effect = destroy, undone_by = result, scope = global,
    //!               phase = immediate, prepared_at_boundary = remove_prepare,
    //!               example(args = "{}"))]
    //!     fn remove(_args: &NoArgs, _ctx: &mut DestroyCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.state.remove` would change.
    //!     #[plan]
    //!     fn remove_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //!
    //!     fn remove_prepare(
    //!         _args: &NoArgs,
    //!         _result: &mut NoResult,
    //!         _ctx: &mut ControlCtx<'_>,
    //!     ) -> Result<Prepared, CommandError> {
    //!         Ok(Prepared::Later)
    //!     }
    //! }
    //! ```
}

mod prepared_resumable_from_a_checkpoint_refused {
    //! A prepared job resumable from a checkpoint: a resume would skip its preparation, and
    //! what it hands on lives in memory.
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{
    //!         CommandError, ControlCtx, EditCtx, JobCtx, JobStep, NoArgs, NoResult, ObserveCtx,
    //!         Plan, Prepared,
    //!     };
    //!
    //!     /// Write the demo, step by step.
    //!     #[command(name = "demo.state.save", effect = persist, phase = background,
    //!               scope = global, resumable = checkpoint,
    //!               prepared_at_boundary = save_prepare, applied_at_boundary = save_apply,
    //!               example(args = "{}"))]
    //!     fn save(
    //!         _args: &NoArgs,
    //!         _result: &mut NoResult,
    //!         _ctx: &mut JobCtx<'_>,
    //!     ) -> Result<JobStep, CommandError> {
    //!         Ok(JobStep::Done)
    //!     }
    //!
    //!     /// What `demo.state.save` would change.
    //!     #[plan]
    //!     fn save_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //!
    //!     fn save_prepare(
    //!         _args: &NoArgs,
    //!         _result: &mut NoResult,
    //!         _ctx: &mut ControlCtx<'_>,
    //!     ) -> Result<Prepared, CommandError> {
    //!         Ok(Prepared::Job(Box::new(0_u32)))
    //!     }
    //!
    //!     fn save_apply(
    //!         _args: &NoArgs,
    //!         _result: &mut NoResult,
    //!         ctx: &mut EditCtx<'_>,
    //!     ) -> Result<JobStep, CommandError> {
    //!         let _given_back = ctx.take_handed();
    //!         Ok(JobStep::Done)
    //!     }
    //! }
    //! ```
}

mod prepared_off_a_job_refused {
    //! A prepared `control` applied at the boundary: only a command of class `persist` or
    //! `destroy`, or a background job, is prepared.
    //!
    //! ```compile_fail
    //! #[t3dd_command::command_set(module = "demo")]
    //! pub mod demo {
    //!     use t3dd_command::{
    //!         Applied, CommandError, ControlCtx, NoArgs, NoResult, ObserveCtx, Plan, Prepared,
    //!     };
    //!
    //!     /// Reset the demo.
    //!     #[command(name = "demo.state.clear", effect = control, scope = global,
    //!               prepared_at_boundary = clear_prepare, example(args = "{}"))]
    //!     fn clear(_args: &NoArgs, _ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
    //!         Ok(NoResult::default())
    //!     }
    //!
    //!     /// What `demo.state.clear` would change.
    //!     #[plan]
    //!     fn clear_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
    //!         Ok(Plan::default())
    //!     }
    //!
    //!     fn clear_prepare(
    //!         _args: &NoArgs,
    //!         _result: &mut NoResult,
    //!         _ctx: &mut ControlCtx<'_>,
    //!     ) -> Result<Prepared, CommandError> {
    //!         Ok(Prepared::Answered(Applied::Done))
    //!     }
    //! }
    //! ```
}
