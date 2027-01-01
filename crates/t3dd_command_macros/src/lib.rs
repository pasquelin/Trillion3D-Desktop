//! `#[command_set]`, `#[command]`, `#[plan]`, `#[event_topic]`, `#[command_args]` and
//! `#[command_result]`: a command is declared once, as a function of a module, and the
//! terminal, MCP, UTCP, the documentation and the internal call all derive from that one
//! declaration.
//!
//! Work package P1, lot `commandes-L2`. Design: `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` (§3.3, §3.3.1, §3.4,
//! §3.6, §3.7.1, §3.9.4, §3.16, §3.18.4, §3.18.6, §4, §9.3, §14).
//!
//! The expansion writes what a person would write by hand with the types of `t3dd_command`
//! (as `t3dd_command` declares its own commands): a static `CommandDecl` per command, the
//! erased entry and plan that call the typed functions, and the static list of the module,
//! `SET`, which its step `declare` gives the registry. `t3dd_command` re-exports every macro,
//! and the code they write names `::t3dd_command` alone: what it needs of the reflection and
//! of the foundation goes through `t3dd_command::__macro_support`, hidden (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.3).
//! `#[command_args]` and `#[command_result]` pose the derivation of the reflection with
//! `#[reflect(crate = "::t3dd_command::__macro_support")]`: its code names `t3dd_command` too,
//! and a crate that declares commands and their types depends on `t3dd_command` alone.
//!
//! ```text
//! #[command_args]
//! #[reflect(name = "frame.step_args", default)]
//! pub struct StepArgs {
//!     /// Number of fixed steps to run.
//!     #[reflect(range(1..=100_000), unit = "count(steps)")]
//!     pub steps: u32,
//! }
//!
//! #[command_set(module = "frame")]
//! pub mod commands {
//!     use t3dd_command::{CommandError, ControlCtx, ObserveCtx, Plan, NoResult};
//!     use super::StepArgs;
//!
//!     /// Advance the simulation by `steps` fixed steps, then stay paused.
//!     #[command(name = "frame.step", effect = control, errors(super::codes::NOT_PAUSED),
//!               example(args = r#"{"steps": 1}"#))]
//!     fn step(args: &StepArgs, ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
//!         …
//!     }
//!
//!     #[plan]
//!     fn step_plan(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
//!         …
//!     }
//! }
//! ```
//!
//! The module is its name written, `module = "frame"`, or the path of the `ModuleName` that
//! declares it, `module = crate::MODULE_NAME`, so that a module whose name is declared writes
//! it once.
//!
//! `#[command_set(…, markers)]` makes the marker of each command public, whatever the
//! visibility of its function, and gathers them in a module `markers` of the set: a crate whose
//! commands are named by other crates or by its tests re-exports them once,
//! `pub use set::markers::*;`, its functions staying private to the set.
//!
//! # What it writes
//!
//! | Item | What it is |
//! |------|------------|
//! | `commands::SET` | the `CommandSet` of the module: its commands and topics, a static |
//! | `commands::StepCommand` | the type of the command `frame.step`, named after its function in `UpperCamelCase` followed by `Command`, with the visibility of its function: `TypedCommand` (its arguments, its result, `DECL`), `StepCommand::NAME` (its name, `"frame.step"`, the one writing every other citation takes), `StepCommand::REF` (its `CommandRef`), `SystemSendable` for what a system may send (a `control` of scope `track`, outside a background job, or a game action), `PlayInput` when it is a game action |
//! | a static `CommandDecl` per command | its address is the identity of the command, `StepCommand::DECL` and `SET` share it |
//! | `commands::JOB_PROGRESS` | the `TopicDecl` of a topic, named after its type alias in `SCREAMING_SNAKE_CASE` |
//!
//! The functions keep their names and bodies; what the expansion adds is named `__t3dd_…`.
//! The attributes `#[command]`, `#[plan]` and `#[event_topic]` are read by the
//! `#[command_set]` of their module: inside it, they need no import, and outside it, they are
//! refused.
//!
//! # A handler
//!
//! A command is a free function of the module, without generic parameter: a lifetime is
//! written `'_`, the shims giving its arguments, its result and its context lifetimes of their
//! own. It takes its arguments by reference (or by value for a `Copy` type) and the context
//! of its class, and either answers its result, `Result<R, CommandError>` (the
//! call is then `Done`), or takes its result in place before its context, `result: &mut R`,
//! and answers `HandlerResult`, to say `Unchanged` or `Pending`. A background job
//! (`phase = background`) takes its result in place and answers
//! `Result<JobStep, CommandError>`, called again while it answers `Continue`.
//!
//! | Class | Context |
//! |-------|---------|
//! | `observe` | `&ObserveCtx<'_>` or `&mut ObserveCtx<'_>` |
//! | `control` | `&mut ControlCtx<'_>` |
//! | `edit` | `&mut EditCtx<'_>` |
//! | `persist` | `&mut PersistCtx<'_>` |
//! | `destroy` | `&mut DestroyCtx<'_>` |
//! | `external` | `&mut ExternalCtx<'_>` |
//! | a game action (`play = input`) | `&mut PlayCtx<'_>` |
//! | a background job | `&mut JobCtx<'_>` |
//!
//! The plan of a command `step` is the function `step_plan`, marked `#[plan]`:
//! `fn(args: &Args, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError>`. Every class but
//! `observe` has one: it says what a dry run would change, without applying it.
//!
//! The summary of a command is the first paragraph of its `///` comment, one line of at most
//! `t3dd_command::grammar::SUMMARY_MAX_CHARS` characters; the paragraphs after it are its
//! details.
//!
//! # The keys of `#[command(…)]`
//!
//! | Key | Meaning |
//! |-----|---------|
//! | `name = "domain.verb"` | required; the grammar of the names, its verb in the closed list |
//! | `effect = observe` … `external` | required, but for a game action (`control`) |
//! | `phase = immediate`, `frame_boundary` or `background` | `frame_boundary` when not said |
//! | `scope = track` or `global` | `track` when not said; only a `track` command is sent by a system |
//! | `title = "key"` | the key of text of its label; its name when not said |
//! | `example(args = "…", result = "…")` | one call at least, repeated for more; `result` when it is deterministic |
//! | `errors(path, …)`, `errors = FAMILY` | the codes it may answer with besides the general ones: statics declared by `error_code!`, one by one, or a constant `&[&ErrorCode]` several commands share |
//! | `undo = none`, `step` or `recoverable` | `none` when not said |
//! | `requires(gpu, window, editor, document_open, audio_device)` | the capabilities of the host it needs |
//! | `when_module_off = refuse`, `allow` or `answers_blocked` | `refuse` when not said |
//! | `admin`, `idempotent`, `alloc_free` | flags |
//! | `destructive` | a command that may take away or replace what exists, of any class but `observe`; always so for `destroy`, and for a command that says its way back |
//! | `way_back = step` | a destructive command undone by a step of the history: an `edit`, or a job applied at the boundary |
//! | `undone_by = "domain.verb"`, `= path` or `= result`; `undone_by(command = "…", while = "…")` | a destructive command undone by another, whose arguments its answer gives; named by its result; or under a condition |
//! | `no_way_back(reason = "…")`, `no_way_back(reason = "…", loses_work)` | the mark « cannot be undone », what is lost in words; with `loses_work`, a person agrees to each call |
//! | `connection_state` | an `observe` command that opens or ends a state of its own connection (a subscription): said to MCP as no read only, idempotent only with `idempotent` |
//! | `play = input`, `rate = <n> per second` | a game action (DEC-136), and its quota per player; the quota of the settings without `rate` |
//! | `takes_several_boundaries = true` or `= false` | required on every `edit` of the boundary: whether it may go on at the next boundary (it reads `EditCtx::past_deadline` or calls `EditCtx::again`); `true` is refused as a step of a batch, before any effect; an edit that cannot know says `true` |
//! | `gesture = "drag"` | an `edit` whose argument `phase`, a choice of `begin`, `update`, `end` in this order, opens, feeds and closes one step |
//! | `priority = interactive`, `normal` or `background`; `resumable = none`, `in_process` or `checkpoint` | a background job: its band, and whether it pauses or resumes from a checkpoint |
//! | `applied_at_boundary = path` | a background job whose end is applied at the boundary of its track: `fn(&Args, &mut Result, &mut EditCtx<'_>) -> Result<JobStep, CommandError>` |
//! | `prepared_at_boundary = path` | a global command of class `persist` or `destroy`, or a global background job, prepared at node S2 of the service lot before its job: `fn(&Args, &mut Result, &mut ControlCtx<'_>) -> Result<Prepared, CommandError>`; then `applied_at_boundary` is open to a background job of class `control` too |
//! | `available = path` | a dynamic condition: `fn(&ObserveCtx<'_>) -> Result<(), CommandError>` |
//! | `checked_by = path` | the scopes of a command whose class follows from its arguments: `fn(&Registry, &Args, Grants) -> Result<bool, CommandError>` |
//! | `since = N`, `deprecated(replaced_by = "…", until = "P3")` | its level of API, and a former name kept as an alias |
//!
//! # A game action
//!
//! `play = input` (DEC-136): class `control`, scope `track`, phase `frame_boundary`,
//! `undo = none`, and `alloc_free` written; its arguments are `Copy`, hold in
//! `t3dd_command::PLAY_ARGS_MAX_BYTES`, and take no path (`FieldFlags::PATH`: a sound plays by
//! a named event). Each rule broken is refused with a message that names it.
//!
//! # A topic
//!
//! ```text
//! /// A job moved forward: its ratio and its stage.
//! #[event_topic(name = "job.progress")]
//! pub type JobProgress;
//! ```
//!
//! An alias written without its type carries the words of an event,
//! `t3dd_command::EventWords`; an alias may name another type of payload,
//! `pub type JobProgress = ProgressPayload;`.
//!
//! # `#[command_args]` and `#[command_result]`
//!
//! Each poses `#[derive(Reflect)]` on the type, through `t3dd_command`
//! (`#[reflect(crate = "::t3dd_command::__macro_support")]`), and only that: the bounds, the
//! units and the documentation of the fields are those of the reflection (`#[reflect(…)]`).
//! Each checks at compile time that the type has a starting value. On a result,
//! `#[reflect(untrusted)]` marks a text that comes from data and `#[reflect(trusted)]` one that
//! comes from the code; on arguments, both are refused.
//!
//! # Refused
//!
//! At the expansion, each refusal naming the command and the rule:
//!
//! - a command without name, class, description or example; an edit of the boundary without
//!   `takes_several_boundaries`;
//! - a class other than `observe` without its plan; a plan without its command;
//! - a context that is not the one of its class; a handler of another shape, generic (a named
//!   lifetime too) or `async`;
//! - a key out of its place: `gesture` and `takes_several_boundaries` off an edit, `destructive`
//!   on an observe command, a destructive command without a way back or its mark, `connection_state` off an observe command, `rate` off a game
//!   action, `priority` and `resumable` off a background job,
//!   `applied_at_boundary` off a background job of class `edit`, `persist` or `destroy` (or a
//!   prepared `control`), `prepared_at_boundary` off a global command of class `persist` or
//!   `destroy` or a global background job, on an `immediate` one, or on a job resumable from
//!   a checkpoint;
//! - an edit `immediate`; a game action against one of its rules;
//! - two commands or two topics of one name in a set; two functions that would name one type
//!   (`foo_bar` and `foo__bar`); a function whose type would be a topic alias; a topic whose
//!   static would be `SET`;
//! - a command, a plan or a topic under `#[cfg(…)]`; a `#[cfg_attr(…)]` that poses a `cfg` on
//!   one of them; a `#[cfg_attr(…)]` that poses a mark of the set on any item of the set. Any
//!   other `#[cfg_attr(…)]` passes, whatever its condition: a path, `all(…)`, `true`, `false`;
//! - an argument of the set that does not read; a topic without name or description.
//!
//! A refused set is written without its marks, its functions and types where they were: the
//! compiler says the refusals, and what the set would have written is missing (`SET`, the
//! types of the commands).
//!
//! At compile time, by the constant functions of `t3dd_command::grammar`, its one copy of
//! each rule: a name outside the grammar (its length, its segments, its verb); a kind of
//! gesture of more than one segment; a summary too long; a gesture without its argument
//! `phase`, or whose `phase` is not a choice of `begin`, `update`, `end`, in this order;
//! arguments taken by value that are not `Copy`; arguments of a game action that are not
//! `Copy`, too large, or that take a path. A type without a starting value is refused by its
//! own attribute, `#[command_args]` or `#[command_result]`. The registry checks the rest when
//! the set enters it: the domain of a name and its owner, its uniqueness among the sets, a path
//! deeper in the arguments of a game action, and again the `phase` of a gesture.
//!
//! The texts of the refusals are proven by the tests of this crate (`src/set/tests.rs`), on
//! the expansion; the examples that must not compile, each beside a twin that does, by the
//! tests of the documentation of `t3dd_command` (`src/derive_refusals.rs`), and the expansion
//! compiled against the registry by its tests (`tests/derive_commands.rs`): this crate may not
//! depend on `t3dd_command`, even for its tests, since `t3dd_command` depends on it.

mod attrs;
mod set;
mod types;

use proc_macro::TokenStream;
use quote::quote;

/// Gathers the commands and topics of an inline module into its static list, `SET`. The
/// attributes are those of the documentation of this crate.
#[proc_macro_attribute]
pub fn command_set(arguments: TokenStream, item: TokenStream) -> TokenStream {
    set::command_set(arguments.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Marks a command of a `#[command_set]` module, which reads it; refused anywhere else.
#[proc_macro_attribute]
pub fn command(_arguments: TokenStream, item: TokenStream) -> TokenStream {
    outside_set("command", item)
}

/// Marks the plan of a command of a `#[command_set]` module, which reads it; refused
/// anywhere else.
#[proc_macro_attribute]
pub fn plan(_arguments: TokenStream, item: TokenStream) -> TokenStream {
    outside_set("plan", item)
}

/// Marks a topic of events of a `#[command_set]` module, which reads it; refused anywhere
/// else.
#[proc_macro_attribute]
pub fn event_topic(_arguments: TokenStream, item: TokenStream) -> TokenStream {
    outside_set("event_topic", item)
}

/// Poses the derivation of the reflection on the arguments of a command, and checks that
/// they have a starting value.
#[proc_macro_attribute]
pub fn command_args(arguments: TokenStream, item: TokenStream) -> TokenStream {
    types::command_type(types::Role::Args, arguments.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Poses the derivation of the reflection on the result of a command, or the payload of a
/// topic, and checks that it has a starting value.
#[proc_macro_attribute]
pub fn command_result(arguments: TokenStream, item: TokenStream) -> TokenStream {
    types::command_type(types::Role::Result, arguments.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The refusal of a mark used outside a set, the item kept so that nothing else fails with it.
fn outside_set(mark: &str, item: TokenStream) -> TokenStream {
    let item = proc_macro2::TokenStream::from(item);
    let error = syn::Error::new(
        proc_macro2::Span::call_site(),
        format!(
            "`#[{mark}]` is read by the `#[command_set]` of its module: write it on an item of an \
             inline module marked `#[command_set]`"
        ),
    )
    .into_compile_error();
    quote!(#error #item).into()
}
